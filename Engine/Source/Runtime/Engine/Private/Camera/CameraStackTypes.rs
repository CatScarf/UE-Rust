use crate::{FLevelViewportInfo, FSceneView, camera_component::UCameraComponent};
use ue_core::{FIntRect, config::FConfigFile};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAspectRatioAxisConstraint {
    MaintainX,
    #[default]
    MaintainY,
    MajorAxis,
}

impl EAspectRatioAxisConstraint {
    /// Resolve local player config and serialized camera overrides to one projection policy.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.rsplit("::").next() {
            Some("AspectRatio_MaintainXFOV") => Ok(Self::MaintainX),
            Some("AspectRatio_MaintainYFOV") => Ok(Self::MaintainY),
            Some("AspectRatio_MajorAxisFOV") => Ok(Self::MajorAxis),
            _ => Err(format!("Unknown aspect axis {value}")),
        }
    }

    /// Merge project settings with the engine's configured local-player defaults.
    pub fn read(project: &FConfigFile) -> Result<Self, String> {
        let engine = std::env::var_os("UE_ENGINE_DIR")
            .map(|root| {
                FConfigFile::optional(&std::path::Path::new(&root).join("Config/BaseEngine.ini"))
            })
            .transpose()
            .map_err(|e| format!("Local player defaults: {e}"))?
            .flatten();
        for file in std::iter::once(project).chain(engine.as_ref()) {
            if let Some(axis) = file
                .values("/Script/Engine.LocalPlayer", "AspectRatioAxisConstraint")
                .last()
            {
                return Self::parse(axis).map_err(|e| format!("Local player aspect policy: {e}"));
            }
        }
        Ok(Self::default())
    }
}

#[derive(Clone, Copy)]
pub struct FMinimalViewInfo<'a> {
    pub pose: FLevelViewportInfo,
    pub camera: Option<&'a UCameraComponent>,
    pub axis: EAspectRatioAxisConstraint,
}

impl FMinimalViewInfo<'_> {
    /// Fit a centered constrained camera into a physical viewport.
    pub fn constrain(rect: FIntRect, ratio: f32) -> FIntRect {
        let (width, height) = (rect.width(), rect.height());
        if width <= 0 || height <= 0 || !ratio.is_finite() || ratio <= 0. {
            return rect;
        }
        if (ratio - width as f32 / height as f32).abs() <= 0.01 {
            return rect;
        }
        let mut output = rect;
        if width as f32 > height as f32 * ratio {
            let w = ((height as f32 * ratio).round() as i32).clamp(1, width);
            output.min.x += (width - w + 1) / 2;
            output.max.x = output.min.x + w;
        } else {
            let h = ((width as f32 / ratio).round() as i32).clamp(1, height);
            output.min.y += (height - h + 1) / 2;
            output.max.y = output.min.y + h;
        }
        output
    }

    /// Compute physical focal length from a horizontal FOV and the selected invariant axis.
    pub fn focal_length(
        rect: FIntRect,
        angle: f32,
        aspect: f32,
        axis: EAspectRatioAxisConstraint,
    ) -> f32 {
        let w = rect.width().max(1) as f32;
        let h = rect.height().max(1) as f32;
        let horizontal = axis == EAspectRatioAxisConstraint::MaintainX
            || axis == EAspectRatioAxisConstraint::MajorAxis && w > h;
        let span = if horizontal { w } else { h * aspect };
        span * 0.5 / (angle.max(0.001).to_radians() * 0.5).tan()
    }

    /// Set the projection and layer camera overrides on the already blended world volumes.
    pub fn apply(&self, view: &mut FSceneView) {
        view.parallel = false;
        view.perspective(self.pose, 1.);
        let Some(camera) = self.camera else { return };
        let axis = if camera.constrain_aspect_ratio {
            view.rect = Self::constrain(view.rect, camera.aspect_ratio);
            view.center = [
                (view.rect.min.x + view.rect.max.x) as f32 * 0.5,
                (view.rect.min.y + view.rect.max.y) as f32 * 0.5,
            ];
            EAspectRatioAxisConstraint::MaintainX
        } else {
            camera.axis_constraint.unwrap_or(self.axis)
        };
        view.focal = Self::focal_length(view.rect, camera.field_of_view, camera.aspect_ratio, axis)
            / (1. + camera.overscan);
        camera
            .post_process
            .blend(&mut view.post_process, camera.post_process_blend_weight);
    }
}
