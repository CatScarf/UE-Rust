use crate::{AActor, UWorld};
use ue_core::{FIntPoint, FIntRect};

#[derive(Clone, Copy)]
pub struct FMaterialPreview {
    pub rect: FIntRect,
    pub inputs: crate::material_input::FMaterialInputs,
    pub light: [f32; 3],
    pub exposure: f32,
}

/// Preserve the translated perspective basis until the previous clip transform is composed.
#[derive(Clone, Copy, Debug)]
pub struct FViewMatrices {
    axes: [[f64; 3]; 3],
    origin: [f64; 3],
    scale: [f64; 2],
    offset: [f64; 2],
    near: f64,
}

impl FViewMatrices {
    /// Invert the unjittered infinite reversed-Z projection and transpose the view rotation.
    fn clip_to_translated_world(&self) -> [[f64; 4]; 4] {
        let [right, up, forward] = self.axes;
        let x = right.map(|c| c / self.scale[0]);
        let y = up.map(|c| c / self.scale[1]);
        let z: [f64; 3] =
            std::array::from_fn(|i| forward[i] - self.offset[0] * x[i] - self.offset[1] * y[i]);
        [
            [x[0], x[1], x[2], 0.],
            [y[0], y[1], y[2], 0.],
            [0., 0., 0., self.near.recip()],
            [z[0], z[1], z[2], 0.],
        ]
    }

    /// Project a homogeneous translated-world vector without applying temporal jitter.
    fn translated_world_to_clip(&self, position: [f64; 4]) -> [f64; 4] {
        let [x, y, z] = self
            .axes
            .map(|axis| axis[0] * position[0] + axis[1] * position[1] + axis[2] * position[2]);
        [
            x * self.scale[0] + z * self.offset[0],
            y * self.scale[1] + z * self.offset[1],
            position[3] * self.near,
            z,
        ]
    }

    /// Compose both view transforms in double precision and apply world rebasing exactly once.
    pub fn clip_to_prev_clip(&self, previous: &Self, world_offset: [f64; 3]) -> [[f32; 4]; 4] {
        let delta: [f64; 3] =
            std::array::from_fn(|i| self.origin[i] - (previous.origin[i] + world_offset[i]));
        self.clip_to_translated_world().map(|mut row| {
            for (i, translation) in delta.into_iter().enumerate() {
                row[i] += translation * row[3];
            }
            previous.translated_world_to_clip(row).map(|v| v as f32)
        })
    }
}

#[derive(Clone)]
pub struct FSceneView {
    pub camera_cut: bool,
    pub realtime_update: bool,
    pub force_camera_visibility_reset: bool,
    pub state_prev_view_info_is_read_only: bool,
    pub origin_offset_this_frame: [f64; 3],
    pub camera_cut_translation_threshold: f32,
    pub editor: bool,
    pub sprite_visibility: Option<[bool; crate::billboard::FSpriteCategory::ALL.len()]>,
    pub show_cameras: bool,
    pub screen_percentage: u32,
    pub resolution_fraction: Option<f32>,
    pub post_process: crate::FPostProcessSettings,
    pub preview_program: Option<std::sync::Arc<crate::material_compiler::FMaterialProgram>>,
    pub surface_override: Option<crate::material_input::FMaterialInputs>,
    pub material_preview: Option<FMaterialPreview>,
    pub rect: FIntRect,
    pub center: [f32; 2],
    pub focal: f32,
    raster_aspect: f64,
    perspective_axes: Option<[[f64; 3]; 3]>,
    horizontal_scale: Option<(f32, f64)>,
    pub near_clip_plane: f32,
    pub parallel: bool,
    pub origin: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub fog: bool,
    pub grid: bool,
    pub grid_transform: Option<ue_core::transform::FTransform>,
    pub grid_size: f32,
    pub grid_interval: f32,
    pub grid_power_of_two: bool,
    pub mode: crate::EViewModeIndex,
    pub buffer: crate::ESceneTextureId,
    pub mesh_edges: bool,
    pub selected: Option<usize>,
    pub additional_selected: std::collections::BTreeSet<usize>,
}

pub struct FViewPrimitive<'a> {
    pub owner: usize,
    pub actor: &'a AActor,
    pub mesh: Option<&'a crate::mesh::FStaticMeshInstance>,
    pub cast_shadow: bool,
}

impl FSceneView {
    pub const DEFAULT_NEAR_CLIP_PLANE: f32 = 10.;

    /// Resolve the perspective near plane in centimeters from the engine settings.
    pub fn configured_near_clip(
        config: Option<&ue_core::config::FConfigFile>,
    ) -> Result<f32, String> {
        let Some(file) = config else {
            return Ok(Self::DEFAULT_NEAR_CLIP_PLANE);
        };
        let planes = file.values("/Script/Engine.Engine", "NearClipPlane");
        let Some(value) = planes.last() else {
            return Ok(Self::DEFAULT_NEAR_CLIP_PLANE);
        };
        let plane = value
            .trim()
            .parse::<f32>()
            .map_err(|e| format!("Parse NearClipPlane {value}: {e}"))?;
        if !plane.is_finite() || plane <= 0. {
            return Err(format!("Invalid NearClipPlane {value}"));
        }
        Ok(plane)
    }

    /// Resolve the optical center in the integer viewport before applying screen percentage.
    pub fn set_display_rect(&mut self, rect: FIntRect) {
        let axis = |center: f32, start: i32, length: i32, dest: i32, span: i32| {
            dest as f32 + (center - start as f32) / length.max(1) as f32 * span as f32
        };
        let old = self.rect;
        self.center = [
            axis(
                self.center[0],
                old.min.x,
                old.width(),
                rect.min.x,
                rect.width(),
            ),
            axis(
                self.center[1],
                old.min.y,
                old.height(),
                rect.min.y,
                rect.height(),
            ),
        ];
        let scale = self.projection_scale()[0];
        self.focal = (scale * f64::from(rect.width().max(1)) * 0.5) as f32;
        self.horizontal_scale = Some((self.focal, scale));
        self.raster_aspect = 1.;
        self.rect = rect;
    }

    /// Retain the perspective matrix coefficient before converting it into pixel units.
    pub fn set_horizontal_fov(&mut self, degrees: f32, zoom: f32) {
        let half_angle = degrees.max(0.001) * std::f32::consts::PI / 360.;
        let scale = f64::from(zoom) / f64::from(half_angle).tan();
        self.focal = self.rect.width().max(1) as f32 * 0.5 * zoom / half_angle.tan();
        self.horizontal_scale = Some((self.focal, scale));
    }

    /// Compute the clip transform from the display aspect before rounding the primary extent.
    pub fn projection_scale(&self) -> [f64; 2] {
        let width = f64::from(self.rect.width().max(1));
        let height = f64::from(self.rect.height().max(1));
        let x = self
            .horizontal_scale
            .filter(|&(focal, _)| focal == self.focal)
            .map(|(_, scale)| scale)
            .unwrap_or_else(|| f64::from(self.focal) * 2. / width);
        let aspect = (width / height * self.raster_aspect) as f32;
        [x, x * f64::from(aspect)]
    }

    /// Resolve the effective y focal length independently of horizontal raster rounding.
    pub fn focal_y(&self) -> f32 {
        (self.projection_scale()[1] * f64::from(self.rect.height().max(1)) * 0.5) as f32
    }

    /// Preserve rotation precision through matrix multiplication while allowing explicit axis overrides.
    pub fn view_axes(&self) -> [[f64; 3]; 3] {
        let axes = [self.right, self.up, self.forward];
        self.perspective_axes
            .filter(|basis| basis.map(|v| v.map(|n| n as f32)) == axes)
            .unwrap_or_else(|| axes.map(|v| v.map(f64::from)))
    }

    /// Capture the unjittered camera before rounding the primary render extent.
    pub fn history_projection(&self) -> FViewMatrices {
        let min = self.rect.min;
        let width = f64::from(self.rect.width().max(1));
        let height = f64::from(self.rect.height().max(1));
        FViewMatrices {
            axes: self.view_axes(),
            origin: self.origin.map(f64::from),
            scale: self.projection_scale(),
            offset: [
                2. * (f64::from(self.center[0]) - f64::from(min.x)) / width - 1.,
                1. - 2. * (f64::from(self.center[1]) - f64::from(min.y)) / height,
            ],
            near: f64::from(self.near_plane()),
        }
    }

    /// Resize the projection around its local origin while retaining the display camera.
    pub fn primary_projection(&self) -> Option<Self> {
        let [w, h] = self.primary_extent();
        let (width, height) = (self.rect.width(), self.rect.height());
        if width <= 0 || height <= 0 || (width as u32, height as u32) == (w, h) {
            return None;
        }
        let mut raster = self.clone();
        let min = self.rect.min;
        let sx = f64::from(w) / f64::from(width);
        let sy = f64::from(h) / f64::from(height);
        raster.rect.max.x = min.x + w as i32;
        raster.rect.max.y = min.y + h as i32;
        raster.center = [
            (f64::from(min.x) + f64::from(self.center[0] - min.x as f32) * sx) as f32,
            (f64::from(min.y) + f64::from(self.center[1] - min.y as f32) * sy) as f32,
        ];
        let [x, _] = self.projection_scale();
        raster.focal = (x * f64::from(w) * 0.5) as f32;
        raster.horizontal_scale = Some((raster.focal, x));
        raster.raster_aspect *= sy / sx;
        raster.resolution_fraction = None;
        raster.screen_percentage = 100;
        Some(raster)
    }

    /// Keep orthographic clipping independent of the perspective projection.
    fn near_plane(&self) -> f32 {
        if self.parallel {
            1.
        } else {
            self.near_clip_plane
        }
    }

    /// Keep GBuffer primitive IDs and the lighting resource table in identical draw order.
    pub fn primitives<'a>(&'a self, world: &'a UWorld) -> impl Iterator<Item = FViewPrimitive<'a>> {
        let ordinary = world
            .actors
            .iter()
            .enumerate()
            .filter(|(i, actor)| actor.visible && !self.hidden(world, *i))
            .map(|(owner, actor)| FViewPrimitive {
                owner,
                actor,
                mesh: world
                    .geometry
                    .as_ref()
                    .and_then(|scene| scene.components.get(owner))
                    .and_then(Option::as_ref),
                cast_shadow: true,
            });
        let cameras = self.camera_proxies(world).map(|proxy| FViewPrimitive {
            owner: proxy.owner,
            actor: &world.actors[proxy.owner],
            mesh: Some(&proxy.mesh),
            cast_shadow: false,
        });
        ordinary.chain(cameras)
    }

    /// Route perspective lit editor sprites through the depth-tested scene compositor.
    pub fn depth_test_sprites(&self) -> bool {
        self.editor
            && !self.parallel
            && self.mode == crate::EViewModeIndex::Lit
            && self.sprite_visibility.is_some()
    }

    /// Exclude temporary hides only from editor cameras and their hit tests.
    pub fn hidden(&self, world: &UWorld, index: usize) -> bool {
        self.editor && world.editor_visibility(index) == Some(false)
    }

    /// Keep visualization primitives out of play, game view and collision previews.
    pub fn camera_proxies<'a>(
        &'a self,
        world: &'a UWorld,
    ) -> impl Iterator<Item = &'a crate::camera_component::UCameraProxyMeshComponent> {
        world
            .partition
            .as_ref()
            .filter(|_| {
                self.editor
                    && self.show_cameras
                    && world
                        .geometry
                        .as_ref()
                        .is_some_and(|s| s.mode == crate::mesh::EMeshView::Source)
            })
            .and_then(|p| p.persistent_level.as_ref())
            .into_iter()
            .flat_map(|level| &level.camera_proxies)
            .filter(|proxy| !self.hidden(world, proxy.owner))
    }

    /// Compute the primary extent without changing editor hit coordinates.
    pub fn primary_extent(&self) -> [u32; 2] {
        let percent = if self.mesh_edges || self.mode == crate::EViewModeIndex::VisualizeBuffer {
            100
        } else {
            if let Some(scale) = self.resolution_fraction {
                return [self.rect.width(), self.rect.height()]
                    .map(|n| (n.max(0) as f32 * scale.clamp(0.25, 2.)).ceil() as u32);
            }
            self.screen_percentage.clamp(25, 200)
        };
        [self.rect.width(), self.rect.height()]
            .map(|n| (n.max(0) as u32).saturating_mul(percent).div_ceil(100))
    }

    /// Test the editor selection mask for a scene instance.
    pub fn is_selected(&self, index: usize) -> bool {
        self.selected == Some(index) || self.additional_selected.contains(&index)
    }

    /// Construct an orthonormal camera around the construction plane.
    pub fn orbit(rect: FIntRect, yaw: f32, tilt: f32, zoom: f32) -> Self {
        let (s, c) = yaw.sin_cos();
        let (st, ct) = tilt.sin_cos();
        let forward = [s * ct, c * ct, -st];
        let center = [
            (rect.min.x + rect.max.x) as f32 * 0.5,
            (rect.min.y + rect.max.y) as f32 * 0.5 + 55.,
        ];
        Self {
            editor: false,
            camera_cut: false,
            realtime_update: true,
            force_camera_visibility_reset: false,
            state_prev_view_info_is_read_only: false,
            origin_offset_this_frame: [0.; 3],
            camera_cut_translation_threshold: 10000.,
            sprite_visibility: None,
            show_cameras: false,
            near_clip_plane: Self::DEFAULT_NEAR_CLIP_PLANE,
            screen_percentage: 100,
            resolution_fraction: None,
            post_process: Default::default(),
            preview_program: None,
            surface_override: None,
            material_preview: None,
            rect,
            center,
            parallel: false,
            raster_aspect: 1.,
            perspective_axes: None,
            horizontal_scale: None,
            focal: rect.width().max(1) as f32 * 0.82 * zoom,
            origin: forward.map(|x| -1200. * x),
            right: [c, -s, 0.],
            up: [s * st, c * st, ct],
            forward,
            fog: true,
            grid: true,
            grid_transform: None,
            grid_size: 10.,
            grid_interval: 10.,
            grid_power_of_two: false,
            mode: Default::default(),
            buffer: Default::default(),
            mesh_edges: false,
            selected: None,
            additional_selected: Default::default(),
        }
    }

    /// Set a saved Unreal perspective transform with horizontal field of view and camera roll.
    pub fn perspective(&mut self, pose: crate::FLevelViewportInfo, zoom: f32) {
        let [pitch, yaw, roll] = pose.cam_rotation.map(|v| f64::from(v).to_radians());
        let (s, c) = yaw.sin_cos();
        let (p, q) = pitch.sin_cos();
        let (r, t) = roll.sin_cos();
        let right = [-s, c, 0.];
        let up = [-p * c, -p * s, q];
        let basis = [
            std::array::from_fn(|i| right[i] * t - up[i] * r),
            std::array::from_fn(|i| right[i] * r + up[i] * t),
            [q * c, q * s, p],
        ];
        self.parallel = false;
        self.horizontal_scale = None;
        self.perspective_axes = Some(basis);
        [self.right, self.up, self.forward] = basis.map(|axis| axis.map(|v| v as f32));
        self.origin = pose.cam_position;
        self.focal = self.rect.width().max(1) as f32 * 0.5 * zoom;
        self.center = [
            (self.rect.min.x + self.rect.max.x) as f32 * 0.5,
            (self.rect.min.y + self.rect.max.y) as f32 * 0.5,
        ];
    }

    /// Fit every corner of a world box inside the orbit camera with room for viewport controls.
    pub fn frame(&mut self, center: [f32; 3], size: [f32; 3]) {
        let w = self.rect.width().max(1) as f32;
        let h = self.rect.height().max(1) as f32;
        self.center = [
            self.rect.min.x as f32 + w * 0.5,
            self.rect.min.y as f32 + h * 0.52,
        ];
        let mut distance = 10_f32;
        for corner in 0..8 {
            let dot = |axis: [f32; 3]| {
                (0..3)
                    .map(|i| axis[i] * size[i] * if corner & (1 << i) == 0 { -0.5 } else { 0.5 })
                    .sum::<f32>()
            };
            let required = (dot(self.right).abs() / w).max(dot(self.up).abs() / h);
            distance = distance.max(2.05 * w * required - dot(self.forward) + 2.);
        }
        self.origin = std::array::from_fn(|i| center[i] - distance * self.forward[i]);
    }

    /// Fit a parallel projection using the horizontal and vertical extents of the box.
    pub fn orthographic(
        &mut self,
        basis: [[f32; 3]; 3],
        center: [f32; 3],
        size: [f32; 3],
        zoom: f32,
    ) {
        let extent = |axis: [f32; 3]| (0..3).map(|i| axis[i].abs() * size[i]).sum::<f32>().max(1.);
        let [right, up, forward] = basis;
        let w = self.rect.width().max(1) as f32;
        let h = self.rect.height().max(1) as f32;
        self.parallel = true;
        self.perspective_axes = None;
        self.horizontal_scale = None;
        self.right = right;
        self.up = up;
        self.forward = forward;
        self.center = [
            self.rect.min.x as f32 + w * 0.5,
            self.rect.min.y as f32 + h * 0.5,
        ];
        self.focal = 0.8 * zoom * (w / extent(right)).min(h / extent(up));
        let depth = extent(forward) * 0.5 + size.iter().sum::<f32>().max(1000.);
        self.origin = std::array::from_fn(|i| center[i] - depth * forward[i]);
    }

    /// Project a point into subpixel viewport coordinates along with its view depth.
    pub fn project_subpixel(&self, p: [f32; 3]) -> Option<(f32, [f32; 2])> {
        let dot = |d: [f32; 3]| (0..3).map(|i| (p[i] - self.origin[i]) * d[i]).sum::<f32>();
        let depth = dot(self.forward);
        if depth < self.near_plane() {
            return None;
        }
        let z = if self.parallel { 1. } else { depth };
        let x = self.center[0] + dot(self.right) * self.focal / z;
        let y = self.center[1] - dot(self.up) * self.focal_y() / z;
        Some((depth, [x, y]))
    }

    /// Project a point through the same basis used by the GPU.
    pub fn project(&self, p: [f32; 3]) -> Option<FIntPoint> {
        let (_, [x, y]) = self.project_subpixel(p)?;
        Some(FIntPoint {
            x: x.round() as i32,
            y: y.round() as i32,
        })
    }

    /// Intersect the three slabs of one world-space box.
    fn distance(origin: [f32; 3], actor: &AActor, ray: [f32; 3]) -> Option<f32> {
        let mut near = f32::NEG_INFINITY;
        let mut far = f32::INFINITY;
        for (i, &d) in ray.iter().enumerate() {
            let center = actor.location[i] - origin[i];
            let half = actor.size[i] * 0.5;
            if d.abs() < 1e-8 {
                if center.abs() > half {
                    return None;
                }
                continue;
            }
            let a = (center - half) / d;
            let b = (center + half) / d;
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near > 0.001 && near <= far).then_some(near)
    }

    /// Intersect one two-sided triangle with the same barycentric test as the shader.
    pub fn triangle(origin: [f32; 3], ray: [f32; 3], face: crate::mesh::Triangle) -> Option<f32> {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let [a, b, c] = face;
        let (e1, e2) = (sub(b, a), sub(c, a));
        let h = cross(ray, e2);
        let det = dot(e1, h);
        if det.abs() < 1e-7 {
            return None;
        }
        let s = sub(origin, a);
        let u = dot(s, h) / det;
        let q = cross(s, e1);
        let v = dot(ray, q) / det;
        let depth = dot(e2, q) / det;
        (u >= 0. && v >= 0. && u + v <= 1. && depth > 0.001).then_some(depth)
    }

    /// Pick the closest visible actor through a physical pixel center.
    pub fn pick(&self, world: &UWorld, point: FIntPoint) -> Option<usize> {
        self.trace(world, point).map(|(i, _)| i)
    }

    /// Clip a world line to the near plane and four viewport edges before projecting it.
    fn clip_line(&self, a: [f32; 3], b: [f32; 3]) -> Option<[(FIntPoint, f32); 2]> {
        let camera = |point: [f32; 3]| {
            let dot = |axis: [f32; 3]| {
                (0..3)
                    .map(|i| (point[i] - self.origin[i]) * axis[i])
                    .sum::<f32>()
            };
            let z = dot(self.forward);
            let w = if self.parallel { 1. } else { z };
            let x = dot(self.right) * self.focal;
            let y = -dot(self.up) * self.focal_y();
            [
                z - self.near_plane().next_up(),
                x + (self.center[0] - self.rect.min.x as f32) * w,
                (self.rect.max.x as f32 - self.center[0]) * w - x,
                y + (self.center[1] - self.rect.min.y as f32) * w,
                (self.rect.max.y as f32 - self.center[1]) * w - y,
            ]
        };
        let (mut start, mut end) = (0_f32, 1_f32);
        for (u, v) in camera(a).into_iter().zip(camera(b)) {
            if u < 0. && v < 0. {
                return None;
            }
            if u < 0. {
                start = start.max(u / (u - v));
            }
            if v < 0. {
                end = end.min(u / (u - v));
            }
        }
        if start > end {
            return None;
        }
        let sample = |t| {
            let p = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
            let depth = (0..3)
                .map(|i| (p[i] - self.origin[i]) * self.forward[i])
                .sum::<f32>();
            self.project(p)
                .map(|pixel| (pixel, if self.parallel { depth } else { depth.recip() }))
        };
        Some([sample(start)?, sample(end)?])
    }

    /// Emit contiguous visible spans using perspective-correct forward depth at each pixel.
    pub fn visible_line(
        &self,
        world: &UWorld,
        a: [f32; 3],
        b: [f32; 3],
        mut emit: impl FnMut(FIntPoint, FIntPoint),
    ) {
        let Some([(p, z0), (q, z1)]) = self.clip_line(a, b) else {
            return;
        };
        let dx = q.x - p.x;
        let dy = q.y - p.y;
        let count = dx.abs().max(dy.abs()).max(1);
        let mut first = None;
        let mut last = p;
        for i in 0..=count {
            let t = i as f32 / count as f32;
            let pixel = FIntPoint {
                x: p.x + (t * dx as f32).round() as i32,
                y: p.y + (t * dy as f32).round() as i32,
            };
            let z = z0 + t * (z1 - z0);
            let depth = if self.parallel { z } else { z.recip() };
            if self.rect.contains(pixel)
                && self.trace(world, pixel).is_none_or(|(_, hit)| hit >= depth)
            {
                first.get_or_insert(pixel);
                last = pixel;
            } else if let Some(start) = first.take() {
                emit(start, last);
            }
        }
        if let Some(start) = first {
            emit(start, last);
        }
    }

    /// Return the row and forward depth of the closest visible surface.
    pub fn trace(&self, world: &UWorld, point: FIntPoint) -> Option<(usize, f32)> {
        let (origin, ray) = self.cursor_ray(point)?;
        if world.geometry.is_some() {
            let mut closest = self
                .mesh_hit(world, origin, ray, false)
                .map(|(i, t, _)| (i, t));
            for proxy in self.camera_proxies(world) {
                let shape = &proxy.mesh;
                let limit = closest.map_or(f32::INFINITY, |(_, t)| t);
                if let Some((_, t)) =
                    shape
                        .tree
                        .find_nearest_hit_triangle(origin, ray, limit, |id| {
                            Self::triangle(origin, ray, *shape.faces.get(id)?)
                        })
                {
                    closest = Some((proxy.owner, t));
                }
            }
            return closest;
        }
        world
            .actors
            .iter()
            .enumerate()
            .filter(|(i, a)| a.visible && !self.hidden(world, *i))
            .filter_map(|(i, a)| Self::distance(origin, a, ray).map(|t| (i, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Return the actor and imported material slot of the frontmost visible source triangle.
    pub fn material_hit(&self, world: &UWorld, point: FIntPoint) -> Option<(usize, usize)> {
        let scene = world
            .geometry
            .as_ref()
            .filter(|s| s.mode == crate::mesh::EMeshView::Source)?;
        let (origin, ray) = self.cursor_ray(point)?;
        let (actor, _, triangle) = self.mesh_hit(world, origin, ray, false)?;
        let slot = scene
            .components
            .get(actor)?
            .as_ref()?
            .material_index(triangle)?;
        Some((actor, slot))
    }

    /// Deproject the pixel center using the same depth convention as the viewport.
    fn cursor_ray(&self, point: FIntPoint) -> Option<([f32; 3], [f32; 3])> {
        if !self.rect.contains(point) {
            return None;
        }
        let x = (point.x as f32 + 0.5 - self.center[0]) / self.focal;
        let y = (self.center[1] - point.y as f32 - 0.5) / self.focal_y();
        let offset = |i: usize| x * self.right[i] + y * self.up[i];
        let (origin, ray) = if self.parallel {
            (
                std::array::from_fn(|i| self.origin[i] + offset(i)),
                self.forward,
            )
        } else {
            (
                self.origin,
                std::array::from_fn(|i| self.forward[i] + offset(i)),
            )
        };

        Some((origin, ray))
    }

    /// Build a world segment from the same projection and pixel centers used to render the view.
    pub fn pointer_segment(&self, point: FIntPoint, distance: f64) -> Option<([f64; 3], [f64; 3])> {
        let (origin, direction) = self.cursor_ray(point)?;
        let start = origin.map(f64::from);
        let length = direction
            .iter()
            .map(|v| f64::from(*v).powi(2))
            .sum::<f64>()
            .sqrt();
        if !distance.is_finite() || distance <= 0. || !length.is_finite() || length <= 0. {
            return None;
        }
        Some((
            start,
            std::array::from_fn(|i| start[i] + f64::from(direction[i]) * distance / length),
        ))
    }

    /// Return the nearest visible face, optionally ignoring the active drag set.
    fn mesh_hit(
        &self,
        world: &UWorld,
        origin: [f32; 3],
        ray: [f32; 3],
        ignore_selected: bool,
    ) -> Option<(usize, f32, usize)> {
        let scene = world.geometry.as_ref()?;
        let mut nearest = None;
        let mut limit = f32::INFINITY;
        for (i, component) in scene.components.iter().enumerate() {
            let Some(shape) = component else { continue };
            if self.hidden(world, i)
                || !world.actors.get(i).is_some_and(|actor| actor.visible)
                || (ignore_selected && self.is_selected(i))
            {
                continue;
            }
            if let Some((id, t)) = shape
                .tree
                .find_nearest_hit_triangle(origin, ray, limit, |id| {
                    Self::triangle(origin, ray, *shape.faces.get(id)?)
                })
            {
                limit = t;
                nearest = Some((i, t, id));
            }
        }
        nearest
    }

    /// Resolve a drag target and orient its geometric normal toward the cursor ray origin.
    pub fn placement_surface(
        &self,
        world: &UWorld,
        point: FIntPoint,
    ) -> Option<([f64; 3], [f64; 3])> {
        let (origin, ray) = self.cursor_ray(point)?;
        let (_, position, normal) = self.surface(world, origin, ray, true)?;
        Some((position, normal))
    }

    /// Resolve visibility hits against the runtime geometry without editor selection exclusions.
    pub fn cursor_hit(
        &self,
        world: &UWorld,
        point: FIntPoint,
        distance: f64,
    ) -> Option<crate::pawn::controller::FHitResult> {
        let (origin, ray) = self.cursor_ray(point)?;
        let (actor, location, normal) = self.surface(world, origin, ray, false)?;
        let start = origin.map(f64::from);
        let length = ray
            .iter()
            .map(|x| f64::from(*x).powi(2))
            .sum::<f64>()
            .sqrt();
        let end = std::array::from_fn(|i| start[i] + f64::from(ray[i]) * distance / length);
        let depth = location
            .iter()
            .zip(start)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        (depth <= distance).then_some(crate::pawn::controller::FHitResult {
            actor,
            location,
            normal,
            start,
            end,
            depth,
            time: depth / distance,
        })
    }

    /// Intersect an unnormalized projection ray and orient the geometric normal toward its origin.
    fn surface(
        &self,
        world: &UWorld,
        origin: [f32; 3],
        ray: [f32; 3],
        ignore_selected: bool,
    ) -> Option<(usize, [f64; 3], [f64; 3])> {
        let (actor, depth, id) = self.mesh_hit(world, origin, ray, ignore_selected)?;
        let [a, b, c] = *world
            .geometry
            .as_ref()?
            .components
            .get(actor)?
            .as_ref()?
            .faces
            .get(id)?;
        let mut normal: [f64; 3] = std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            f64::from(b[j] - a[j]) * f64::from(c[k] - a[k])
                - f64::from(b[k] - a[k]) * f64::from(c[j] - a[j])
        });
        let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !length.is_finite() || length <= f64::EPSILON {
            return None;
        }
        let dot = normal
            .iter()
            .zip(ray)
            .map(|(v, d)| v * f64::from(d))
            .sum::<f64>();
        normal = normal.map(|v| if dot > 0. { -v / length } else { v / length });
        Some((
            actor,
            std::array::from_fn(|i| f64::from(origin[i]) + f64::from(depth) * f64::from(ray[i])),
            normal,
        ))
    }
}
