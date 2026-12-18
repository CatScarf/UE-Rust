use crate::texture_render_target_2d::UTextureRenderTarget2D;
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, transform::FTransform};

/// Camera projection mode matching UE's ECameraProjectionMode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ECameraProjectionMode {
    Perspective,
    Orthographic,
}

/// Captures matching UE's ESceneCaptureSource channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ESceneCaptureSource {
    SceneColorHDR,
    SceneColorHDRNoAlpha,
    FinalColorLDR,
    SceneColorSceneDepth,
    SceneDepth,
    DeviceDepth,
    Normal,
    BaseColor,
    FinalColorHDR,
}

/// Composite blending mode matching ESceneCaptureCompositeMode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ESceneCaptureCompositeMode {
    Overwrite,
    Additive,
    Composite,
}

/// Projection parameters produced by a 2D scene capture component.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSceneCaptureView {
    pub origin: [f64; 3],
    pub forward: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub projection: ECameraProjectionMode,
    pub fov_degrees: f32,
    pub ortho_width: f32,
    pub near_clip: f32,
    pub aspect: f32,
}

/// Snapshot capture component writing scene color or depth into a 2D render target.
#[derive(Clone, Debug)]
pub struct USceneCaptureComponent2D {
    pub projection_type: ECameraProjectionMode,
    pub fov_angle: f32,
    pub ortho_width: f32,
    pub overscan: f32,
    pub texture_target: Option<String>,
    pub composite_mode: ESceneCaptureCompositeMode,
    pub capture_source: ESceneCaptureSource,
    pub post_process_blend_weight: f32,
    pub custom_near_clipping_plane: Option<f32>,
    pub capture_every_frame: bool,
    pub capture_on_movement: bool,
    pub relative_transform: FTransform,
}

impl Default for USceneCaptureComponent2D {
    /// Initialize capture defaults matching USceneCaptureComponent2D's UE 6 constructor.
    fn default() -> Self {
        Self {
            projection_type: ECameraProjectionMode::Perspective,
            fov_angle: 90.,
            ortho_width: 512.,
            overscan: 0.,
            texture_target: None,
            composite_mode: ESceneCaptureCompositeMode::Overwrite,
            capture_source: ESceneCaptureSource::SceneColorHDR,
            post_process_blend_weight: 1.,
            custom_near_clipping_plane: None,
            capture_every_frame: true,
            capture_on_movement: true,
            relative_transform: FTransform::identity(),
        }
    }
}

impl USceneCaptureComponent2D {
    /// Decode a 32-bit little-endian float from a serialized FloatProperty tag.
    fn tag_f32(tag: &FPropertyTag<'_>, name: &str) -> Result<f32, String> {
        let bytes: [u8; 4] = tag
            .data
            .try_into()
            .map_err(|_| format!("{name}: expected 4 bytes"))?;
        Ok(f32::from_le_bytes(bytes))
    }

    /// Parse scalar lens and flag properties from tagged component fields.
    fn read_scalars(&mut self, tags: &[FPropertyTag<'_>]) -> Result<(), String> {
        if let Some(tag) = tags.iter().find(|t| t.name == "FOVAngle") {
            self.fov_angle = Self::tag_f32(tag, "FOVAngle")?.clamp(0.001, 360.);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "OrthoWidth") {
            self.ortho_width = Self::tag_f32(tag, "OrthoWidth")?;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "Overscan") {
            self.overscan = Self::tag_f32(tag, "Overscan")?.clamp(0., 1.);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "PostProcessBlendWeight") {
            self.post_process_blend_weight =
                Self::tag_f32(tag, "PostProcessBlendWeight")?.clamp(0., 1.);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bCaptureEveryFrame") {
            self.capture_every_frame = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bCaptureOnMovement") {
            self.capture_on_movement = tag.flags & 16 != 0;
        }
        if tags
            .iter()
            .find(|t| t.name == "bOverride_CustomNearClippingPlane")
            .is_some_and(|t| t.flags & 16 != 0)
            && let Some(tag) = tags.iter().find(|t| t.name == "CustomNearClippingPlane")
        {
            self.custom_near_clipping_plane = Some(Self::tag_f32(tag, "CustomNearClippingPlane")?);
        }
        Ok(())
    }

    /// Parse capture settings from component properties inside a map or Blueprint package.
    pub fn read(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut out = Self::default();
        out.read_scalars(tags)?;
        if let Some(tag) = tags.iter().find(|t| t.name == "ProjectionType") {
            let v = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("ProjectionType: {e}"))?;
            if v.contains("Orthographic") {
                out.projection_type = ECameraProjectionMode::Orthographic;
            }
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "CompositeMode") {
            let v = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("CompositeMode: {e}"))?;
            out.composite_mode = match v.as_str() {
                "SCCM_Additive" => ESceneCaptureCompositeMode::Additive,
                "SCCM_Composite" => ESceneCaptureCompositeMode::Composite,
                _ => ESceneCaptureCompositeMode::Overwrite,
            };
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "CaptureSource") {
            let v = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("CaptureSource: {e}"))?;
            out.capture_source = Self::parse_source(&v);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "TextureTarget") {
            let index = FArchive::new(tag.data)
                .i32("TextureTarget")
                .map_err(|e| format!("TextureTarget: {e}"))?;
            if index < 0 {
                out.texture_target = package
                    .imported_package(index)
                    .map_err(|e| format!("TextureTarget import: {e}"))?
                    .map(str::to_owned);
            }
        }
        Ok(out)
    }

    /// Map serialized UE capture source enum names into ESceneCaptureSource variants.
    fn parse_source(name: &str) -> ESceneCaptureSource {
        if name.contains("FinalColorLDR") {
            ESceneCaptureSource::FinalColorLDR
        } else if name.contains("FinalColorHDR") {
            ESceneCaptureSource::FinalColorHDR
        } else if name.contains("SceneColorHDRNoAlpha") {
            ESceneCaptureSource::SceneColorHDRNoAlpha
        } else if name.contains("SceneColorSceneDepth") {
            ESceneCaptureSource::SceneColorSceneDepth
        } else if name.contains("SceneDepth") {
            ESceneCaptureSource::SceneDepth
        } else if name.contains("DeviceDepth") {
            ESceneCaptureSource::DeviceDepth
        } else if name.contains("Normal") {
            ESceneCaptureSource::Normal
        } else if name.contains("BaseColor") {
            ESceneCaptureSource::BaseColor
        } else {
            ESceneCaptureSource::SceneColorHDR
        }
    }

    /// Build orthonormal basis vectors and lens parameters for the capture pass.
    pub fn capture_view(
        &self,
        actor_transform: FTransform,
        target: &UTextureRenderTarget2D,
    ) -> FSceneCaptureView {
        let world = actor_transform.child(self.relative_transform, [false; 3]);
        let forward = world.rotation.rotate([1., 0., 0.]);
        let right = world.rotation.rotate([0., 1., 0.]);
        let up = world.rotation.rotate([0., 0., 1.]);
        let w = target.size_x.max(1) as f32;
        let h = target.size_y.max(1) as f32;
        FSceneCaptureView {
            origin: world.translation,
            forward,
            right,
            up,
            projection: self.projection_type,
            fov_degrees: (self.fov_angle * (1. + self.overscan)).clamp(1., 179.),
            ortho_width: self.ortho_width * (1. + self.overscan),
            near_clip: self.custom_near_clipping_plane.unwrap_or(10.).max(0.01),
            aspect: w / h,
        }
    }

    /// Generate the normalized ray origin and direction for a normalized viewport coordinate.
    fn pixel_ray(view: &FSceneCaptureView, nx: f64, ny: f64) -> ([f64; 3], [f64; 3]) {
        match view.projection {
            ECameraProjectionMode::Perspective => {
                let tan_x = (0.5 * view.fov_degrees.to_radians()).tan() as f64;
                let tan_y = tan_x / f64::from(view.aspect);
                let d = [
                    view.forward[0] + view.right[0] * nx * tan_x + view.up[0] * ny * tan_y,
                    view.forward[1] + view.right[1] * nx * tan_x + view.up[1] * ny * tan_y,
                    view.forward[2] + view.right[2] * nx * tan_x + view.up[2] * ny * tan_y,
                ];
                let len = d[0].hypot(d[1]).hypot(d[2]).max(1e-9);
                (view.origin, [d[0] / len, d[1] / len, d[2] / len])
            }
            ECameraProjectionMode::Orthographic => {
                let hw = 0.5 * f64::from(view.ortho_width);
                let hh = hw / f64::from(view.aspect);
                let o = [
                    view.origin[0] + view.right[0] * nx * hw + view.up[0] * ny * hh,
                    view.origin[1] + view.right[1] * nx * hw + view.up[1] * ny * hh,
                    view.origin[2] + view.right[2] * nx * hw + view.up[2] * ny * hh,
                ];
                (o, view.forward)
            }
        }
    }

    /// Combine a captured texel with the existing target texel according to CompositeMode.
    fn blend_texel(mode: ESceneCaptureCompositeMode, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
        match mode {
            ESceneCaptureCompositeMode::Overwrite => src,
            ESceneCaptureCompositeMode::Additive => [
                dst[0] + src[0],
                dst[1] + src[1],
                dst[2] + src[2],
                dst[3].max(src[3]),
            ],
            ESceneCaptureCompositeMode::Composite => {
                let inv_a = (1. - src[3]).clamp(0., 1.);
                [
                    src[0] + dst[0] * inv_a,
                    src[1] + dst[1] * inv_a,
                    src[2] + dst[2] * inv_a,
                    src[3] + dst[3] * inv_a,
                ]
            }
        }
    }

    /// Trace capture rays across the target surface and blend using CompositeMode.
    pub fn capture_scene<F>(
        &self,
        actor_transform: FTransform,
        target: &mut UTextureRenderTarget2D,
        mut sample_ray: F,
    ) -> Result<(), String>
    where
        F: FnMut([f64; 3], [f64; 3]) -> [f32; 4],
    {
        let view = self.capture_view(actor_transform, target);
        let res = target
            .resource
            .as_mut()
            .ok_or("Capture target has released resource")?;
        let (w, h) = (res.width, res.height);
        for y in 0..h {
            let ny = 1. - 2. * (y as f64 + 0.5) / h as f64;
            for x in 0..w {
                let nx = 2. * (x as f64 + 0.5) / w as f64 - 1.;
                let (origin, dir) = Self::pixel_ray(&view, nx, ny);
                let src = sample_ray(origin, dir);
                let dst = res.get_pixel(x, y);
                res.set_pixel(x, y, Self::blend_texel(self.composite_mode, src, dst));
            }
        }
        res.draw_count += 1;
        res.update_mips();
        Ok(())
    }
}
