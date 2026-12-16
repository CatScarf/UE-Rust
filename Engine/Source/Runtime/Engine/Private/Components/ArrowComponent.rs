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

    /// Project the position stream without carrying editor material attributes.
    pub fn triangles(
        &self,
        actor: FTransform,
        view: &FSceneView,
        mut emit: impl FnMut([[f32; 3]; 3]),
    ) {
        self.mesh(actor, view, |face| emit(face.map(|v| v.position)));
    }

    /// Build the smooth vertex normals needed by the editor material.
    pub fn mesh(&self, actor: FTransform, view: &FSceneView, emit: impl FnMut([FArrowVertex; 3])) {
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

    /// Submit editor geometry to position-only consumers.
    pub fn triangles(&self, view: &FSceneView, mut emit: impl FnMut([[f32; 3]; 3])) {
        self.mesh(view, |face| emit(face.map(|v| v.position)));
    }

    /// Apply the actor's screen-size limit before generating vertex attributes.
    pub fn mesh(&self, view: &FSceneView, emit: impl FnMut([FArrowVertex; 3])) {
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

    /// Transform arrow vertices with the same uniform editor scale as the scene proxy.
    fn triangles_scaled(&self, factor: f64, mut emit: impl FnMut([FArrowVertex; 3])) {
        let scale = self.size * factor;
        let vertex = |p: [f64; 3], n: [f64; 3]| {
            let n = std::array::from_fn(|k| n[k] * self.transform.scale[k].signum());
            FArrowVertex {
                position: self
                    .transform
                    .position(p.map(|v| v * scale))
                    .map(|v| v as f32),
                normal: self.transform.rotation.rotate(n).map(|v| v as f32),
            }
        };
        let head = Self::SCALE * 0.2;
        let tip = vertex([self.length, 0., 0.], [-1., 0., 0.]);
        let rim: [_; 32] = std::array::from_fn(|i| Self::cone_point(i, self.length, head));
        let faces: [_; 32] = std::array::from_fn(|i| {
            let a = rim[(i + 1) % 32];
            let b = rim[i];
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        });
        let edge: [_; 32] = std::array::from_fn(|i| {
            let n: [f64; 3] = std::array::from_fn(|k| faces[(i + 31) % 32][k] + faces[i][k]);
            let length = n.iter().map(|x| x * x).sum::<f64>().sqrt();
            vertex(
                rim[i],
                if length > 0. {
                    n.map(|x| x / length)
                } else {
                    [0.; 3]
                },
            )
        });
        for i in 0..32 {
            emit([tip, edge[(i + 1) % 32], edge[i]]);
        }
        Self::shaft(self.length - 0.5 * head, vertex, emit);
    }

    /// Evaluate the circular section of the negative-scale cone in local space.
    fn cone_point(i: usize, end: f64, head: f64) -> [f64; 3] {
        let azimuth = std::f32::consts::TAU * (i as f32 / 32.);
        let half = 10_f32.to_radians().sin();
        let (s, c) = (azimuth.sin() * half).atan2(azimuth.cos() * half).sin_cos();
        let square = half * half;
        let r2 = square * square / (square * (s * s) + square * (c * c));
        let width = 2. * (1. - r2).sqrt() * r2.sqrt();
        [
            end - head * f64::from(1. - 2. * r2),
            -head * f64::from(width * c),
            -head * f64::from(width * s),
        ]
    }

    /// Share radial normals across the cylinder walls and both end fans.
    fn shaft(
        end: f64,
        vertex: impl Fn([f64; 3], [f64; 3]) -> FArrowVertex,
        mut emit: impl FnMut([FArrowVertex; 3]),
    ) {
        let radius = Self::SCALE * 0.03;
        let ring = |x: f64| -> [FArrowVertex; 16] {
            std::array::from_fn(|i| {
                let (s, c) = (std::f64::consts::TAU * ((i + 1) as f64 / 16.)).sin_cos();
                vertex([x, radius * s, radius * c], [0., s, c])
            })
        };
        let a = ring(0.);
        let b = ring(end);
        for i in 1..16 {
            let j = (i + 1) % 16;
            emit([a[0], a[i], a[j]]);
            emit([b[j], b[i], b[0]]);
        }
        for i in 0..16 {
            let j = (i + 1) % 16;
            emit([a[i], b[i], a[j]]);
            emit([b[i], b[j], a[j]]);
        }
    }
}

#[derive(Clone, Copy)]
pub struct FArrowVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}
