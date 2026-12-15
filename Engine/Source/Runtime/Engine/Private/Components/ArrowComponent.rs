use crate::{FSceneView, UWorld};
use ue_core::{FIntPoint, color::FLinearColor, transform::FTransform};

#[derive(Clone, Copy, Default)]
pub(crate) struct FArrowDefaults {
    color: Option<u32>,
    size: Option<f64>,
    length: Option<f64>,
    scaled: Option<bool>,
    screen_size: Option<f64>,
    visible: Option<bool>,
}

impl FArrowDefaults {
    /// Decode native arrow properties without replacing absent template values.
    pub(crate) fn read(
        fields: &[core_uobject::property::FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mut result = Self::default();
        for tag in fields {
            let scalar = || -> Result<f64, String> {
                let raw = tag
                    .data
                    .try_into()
                    .map_err(|e| format!("Arrow {} data: {e}", tag.name))?;
                let value = f32::from_le_bytes(raw);
                if !value.is_finite() {
                    return Err(format!("Nonfinite arrow {}", tag.name));
                }
                Ok(f64::from(value))
            };
            match tag.name.as_str() {
                "ArrowSize" => {
                    result.size = Some(scalar().map_err(|e| format!("Arrow scale: {e}"))?)
                }
                "ArrowLength" => {
                    result.length = Some(scalar().map_err(|e| format!("Arrow span: {e}"))?)
                }
                "ScreenSize" => {
                    result.screen_size =
                        Some(scalar().map_err(|e| format!("Arrow screen extent: {e}"))?)
                }
                "ArrowColor" => {
                    let raw = tag
                        .data
                        .try_into()
                        .map_err(|e| format!("Arrow color: {e}"))?;
                    result.color = Some(u32::from_le_bytes(raw) & 0xffffff);
                }
                "bIsScreenSizeScaled" => result.scaled = Some(tag.flags & 16 != 0),
                "bVisible" => result.visible = Some(tag.flags & 16 != 0),
                _ => {}
            }
        }
        Ok(result)
    }

    /// Fill only properties not serialized by a more derived component.
    pub(crate) fn inherit(&mut self, base: Self) {
        self.color = self.color.or(base.color);
        self.size = self.size.or(base.size);
        self.length = self.length.or(base.length);
        self.scaled = self.scaled.or(base.scaled);
        self.screen_size = self.screen_size.or(base.screen_size);
        self.visible = self.visible.or(base.visible);
    }

    /// Store actor-relative geometry so editor transforms can move it without reloading.
    pub(crate) fn attach(self, relative: FTransform) -> Option<FArrowSceneProxy> {
        self.visible.unwrap_or(true).then_some(FArrowSceneProxy {
            relative,
            size: self.size.unwrap_or(1.),
            length: self.length.unwrap_or(UArrowComponent::SCALE),
            color: self.color.unwrap_or(0xff0000),
            screen_size: self.scaled.unwrap_or(false).then_some(
                self.screen_size
                    .unwrap_or(UArrowComponent::DEFAULT_SCREEN_SIZE),
            ),
        })
    }
}

pub struct FArrowSceneProxy {
    relative: FTransform,
    size: f64,
    length: f64,
    pub color: u32,
    screen_size: Option<f64>,
}

impl FArrowSceneProxy {
    /// Apply projection scaling only for components which request a screen-space limit.
    pub fn project(
        &self,
        actor: FTransform,
        view: &FSceneView,
        mut emit: impl FnMut([FIntPoint; 3]),
    ) {
        self.triangles(actor, view, |points| {
            UArrowComponent::project_triangle(view, points, &mut emit)
        });
    }

    /// Emit the same world geometry for hardware rasterization and fallback projection.
    pub fn triangles(&self, actor: FTransform, view: &FSceneView, emit: impl FnMut([[f32; 3]; 3])) {
        let component = UArrowComponent {
            transform: actor.child(self.relative, [false; 3]),
            size: self.size,
            length: self.length,
            color: self.color,
        };
        let scale = self
            .screen_size
            .map_or(1., |size| component.screen_scale(view, size));
        component.triangles_scaled(scale, emit);
    }
}

pub struct UArrowComponent {
    pub transform: FTransform,
    pub color: u32,
    pub size: f64,
    pub length: f64,
}

impl UArrowComponent {
    const DEFAULT_SCREEN_SIZE: f64 = 0.0025;
    const SCALE: f64 = 80.0;

    /// Resolve the editor-only arrow attached to a loaded actor root.
    pub fn for_actor(world: &UWorld, owner: usize) -> Option<Self> {
        let partition = world.partition.as_ref()?;
        let mut transform = *partition.transforms.get(owner)?;
        let color = match partition.actors.get(owner)?.class.as_str() {
            "PlayerStart" => 0x96c8ff,
            "SkyAtmosphere" => {
                transform.scale = [1.; 3];
                0x96c8ff
            }
            "DirectionalLight" => {
                transform.scale = [1.; 3];
                let light = partition.lights.iter().find(|light| light.owner == owner)?;
                if !light.visible {
                    return None;
                }
                let [r, g, b] = light.color;
                u32::from_le_bytes(FLinearColor([r, g, b, 1.]).to_bgra()) & 0xffffff
            }
            _ => return None,
        };
        Some(Self {
            transform,
            color,
            size: 1.,
            length: Self::SCALE,
        })
    }

    /// Limit perspective growth while preserving authored scale in parallel views.
    pub fn view_scale(&self, view: &FSceneView) -> f64 {
        self.screen_scale(view, Self::DEFAULT_SCREEN_SIZE)
    }

    /// Calculate the projected size threshold for a perspective camera.
    fn screen_scale(&self, view: &FSceneView, size: f64) -> f64 {
        if view.parallel {
            return 1.;
        }
        let depth = (0..3)
            .map(|i| {
                (self.transform.translation[i] - f64::from(view.origin[i]))
                    * f64::from(view.forward[i])
            })
            .sum::<f64>();
        let extent = view.rect.width().max(view.rect.height()).max(1);
        let zoom = 2. * f64::from(view.focal) / f64::from(extent);
        if zoom == 0. {
            1.
        } else {
            (depth * size / zoom).abs().min(1.)
        }
    }

    /// Project the local positive-X shaft and cone into the editor primitive overlay.
    pub fn project(&self, view: &FSceneView, mut emit: impl FnMut([FIntPoint; 3])) {
        self.triangles(view, |points| {
            Self::project_triangle(view, points, &mut emit)
        });
    }

    /// Submit an editor component in world space before projection and depth clipping.
    pub fn triangles(&self, view: &FSceneView, emit: impl FnMut([[f32; 3]; 3])) {
        self.triangles_scaled(self.view_scale(view), emit);
    }

    /// Project a complete visible triangle for orthographic and diagnostic overlays.
    fn project_triangle(
        view: &FSceneView,
        points: [[f32; 3]; 3],
        emit: &mut impl FnMut([FIntPoint; 3]),
    ) {
        if let [Some(a), Some(b), Some(c)] = points.map(|p| view.project(p)) {
            emit([a, b, c]);
        }
    }

    /// Build the local shaft and cone using a common scale at the component origin.
    fn triangles_scaled(&self, factor: f64, mut emit: impl FnMut([[f32; 3]; 3])) {
        let scale = self.size * factor;
        let project = |x: f64, y: f64, z: f64| {
            let p = self.transform.position([x * scale, y * scale, z * scale]);
            p.map(|v| v as f32)
        };
        let ring = |i: usize, count: usize, x, radius: f64| {
            let (s, c) = (std::f64::consts::TAU * (i % count) as f64 / count as f64).sin_cos();
            project(x, radius * c, radius * s)
        };
        let mut face = |a, b, c| emit([a, b, c]);
        let head = Self::SCALE * 0.2;
        let radius = Self::SCALE * 0.03;
        let end = self.length - head * 0.5;
        let base = project(0., 0., 0.);
        let cap = project(end, 0., 0.);
        for i in 0..16 {
            let a = ring(i, 16, 0., radius);
            let b = ring(i + 1, 16, 0., radius);
            let c = ring(i, 16, end, radius);
            let d = ring(i + 1, 16, end, radius);
            face(a, b, c);
            face(c, b, d);
            face(base, b, a);
            face(cap, c, d);
        }
        let (s, c) = 20_f64.to_radians().sin_cos();
        let rim = |i| ring(i, 32, self.length - head * c, head * s);
        let tip = project(self.length, 0., 0.);
        for i in 0..32 {
            face(tip, rim(i), rim(i + 1));
        }
    }
}
