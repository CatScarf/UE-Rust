use super::{Action, Canvas};
use slate_core::{Point, Rect};
use ue_engine::{FSceneView, UWorld};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ELevelViewportType {
    Perspective,
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}

impl ELevelViewportType {
    pub const VIEWS: [Self; 7] = [
        Self::Perspective,
        Self::Top,
        Self::Bottom,
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
    ];

    /// Name the current camera in the viewport switcher.
    pub fn caption(self) -> &'static str {
        let label = match self {
            Self::Perspective => "Perspective",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Front => "Front",
            Self::Back => "Back",
        };
        slate_core::FText::localized("UICommands.EditorViewportCommands", label, label)
    }

    /// Return screen right, screen up and view direction for an orthographic viewport.
    fn basis(self) -> Option<[[f32; 3]; 3]> {
        let x = [1., 0., 0.];
        let y = [0., 1., 0.];
        let z = [0., 0., 1.];
        let neg = |v: [f32; 3]| v.map(|f| -f);
        Some(match self {
            Self::Perspective => return None,
            Self::Top => [y, x, neg(z)],
            Self::Bottom => [neg(y), x, z],
            Self::Front => [neg(y), z, neg(x)],
            Self::Back => [y, z, x],
            Self::Left => [x, z, neg(y)],
            Self::Right => [neg(x), z, y],
        })
    }
}

pub struct Camera {
    pub game_view: bool,
    pub last_grid: bool,
    pub last_mesh_edges: bool,
    pub widget: super::widget::FWidget,
    pub controller: editor_viewport::FEditorCameraController,
    pub offset: [f32; 3],
    pub speed: editor_viewport::FEditorViewportCameraSpeedSettings,
    pub fixed_exposure: bool,
    pub ev100: f32,
    pub pose: Option<ue_engine::FLevelViewportInfo>,
    pub projection: ELevelViewportType,
    pub pan: [f32; 2],
    pub frame: Option<([f32; 3], [f32; 3])>,
    pub yaw: f32,
    pub tilt: f32,
    pub zoom: f32,
    pub fov_angle: f32,
    pub grid: bool,
    pub alignment: super::grid_alignment::UGridAlignmentSubsystem,
    pub mode: ue_engine::EViewModeIndex,
    pub mesh_edges: bool,
}

impl Default for Camera {
    /// Look down at the floor from a raised diagonal position.
    fn default() -> Self {
        Self {
            widget: Default::default(),
            controller: Default::default(),
            offset: [0.; 3],
            speed: Default::default(),
            fixed_exposure: false,
            ev100: 0.,
            pose: None,
            pan: [0.; 2],
            projection: ELevelViewportType::Perspective,
            frame: None,
            yaw: 0.63,
            tilt: 0.44,
            zoom: 1.,
            fov_angle: 90.,
            grid: true,
            game_view: false,
            last_grid: false,
            last_mesh_edges: false,
            alignment: Default::default(),
            mode: Default::default(),
            mesh_edges: false,
        }
    }
}

impl Camera {
    /// Swap the two show flag sets without changing the camera or actor selection.
    pub fn set_game_view(&mut self, enable: bool) {
        if enable == self.game_view
            || (enable && self.projection != ELevelViewportType::Perspective)
        {
            return;
        }
        std::mem::swap(&mut self.grid, &mut self.last_grid);
        std::mem::swap(&mut self.mesh_edges, &mut self.last_mesh_edges);
        self.game_view = enable;
    }

    /// Build the current view and decoration flags.
    pub fn view(&self, rect: Rect, selected: Option<usize>) -> FSceneView {
        let mut view = FSceneView::orbit(rect, self.yaw, self.tilt, self.zoom);
        if let Some(basis) = self.projection.basis() {
            let (center, size) = self.frame.unwrap_or(([0.; 3], [1000.; 3]));
            view.orthographic(basis, center, size, self.zoom);
            view.center[0] += self.pan[0];
            view.center[1] += self.pan[1];
        } else if let Some(pose) = self.pose {
            view.perspective(pose, self.zoom);
        } else if let Some((center, size)) = self.frame {
            view.frame(center, size);
        }
        if !view.parallel {
            view.focal = rect.width().max(1) as f32 * 0.5 * self.zoom
                / (self.fov_angle.to_radians() * 0.5).tan();
            for (value, d) in view.origin.iter_mut().zip(self.offset) {
                *value += d;
            }
        }
        view.grid = self.grid;
        view.grid_transform = self.alignment.offset();
        view.grid_size = self.widget.increments[0];
        view.mode = self.mode;
        view.mesh_edges = self.mesh_edges;
        view.selected = selected.filter(|_| !self.game_view);
        view
    }

    /// Reserve the GPU viewport and draw the transform handles in Slate.
    pub fn paint(&self, ui: &mut Canvas, rect: Rect, world: &UWorld, selected: Option<usize>) {
        ui.draw.set_clip(rect);
        ui.draw.viewport(rect);
        ui.hit(rect, Action::Orbit);
        let view = self.view(rect, selected);
        if (world.partition.is_none()
            || world.geometry.is_some() && self.widget.mode != super::EWidgetMode::Select)
            && let Some(index) = view.selected
            && let Some(actor) = world.actors.get(index)
            && actor.visible
            && let Some(p) = view.project(world.pivot(index))
            && rect.contains(p)
        {
            for (i, color) in [0xf14c41, 0x83ce40, 0x278ef1].into_iter().enumerate() {
                let mut tip = world.pivot(index);
                let distance = (0..3)
                    .map(|j| (tip[j] - view.origin[j]) * view.forward[j])
                    .sum::<f32>();
                let length = if view.parallel {
                    80. / view.focal
                } else {
                    distance * 0.095 * (self.fov_angle.to_radians() * 0.5).tan() / self.zoom
                };
                if let Some(t) = world
                    .partition
                    .as_ref()
                    .and_then(|p| p.transforms.get(index))
                {
                    for (v, d) in tip.iter_mut().zip(self.widget.axis(*t, i)) {
                        *v += d * length;
                    }
                } else {
                    tip[i] += length;
                }
                if let Some(q) = view.project(tip)
                    && rect.contains(q)
                {
                    let dx = (q.x - p.x) as f32;
                    let dy = (q.y - p.y) as f32;
                    let norm = dx.hypot(dy);
                    if norm < 14. {
                        continue;
                    }
                    let end = |side: f32| Point {
                        x: q.x - ((13. * dx + side * dy) / norm) as i32,
                        y: q.y - ((13. * dy - side * dx) / norm) as i32,
                    };
                    for d in -1..=1 {
                        ui.draw.line(p.x + d, p.y, q.x + d, q.y, color);
                    }
                    ui.draw.triangle([q, end(5.), end(-5.)], color);
                    ui.hit(
                        Rect::new(q.x - 9, q.y - 9, q.x + 10, q.y + 10),
                        Action::Axis(i),
                    );
                }
            }
            if self.widget.mode == super::EWidgetMode::Translate && world.geometry.is_some() {
                let handle = Rect::new(p.x - 7, p.y - 7, p.x + 7, p.y + 7);
                let thickness = if handle.contains(ui.pointer) { 5 } else { 3 };
                for edge in [handle.min.y, handle.max.y] {
                    ui.draw.fill(
                        Rect::new(
                            handle.min.x,
                            edge - thickness / 2,
                            handle.max.x,
                            edge + (thickness + 1) / 2,
                        ),
                        0xe3e3e3,
                    );
                }
                for edge in [handle.min.x, handle.max.x] {
                    ui.draw.fill(
                        Rect::new(
                            edge - thickness / 2,
                            handle.min.y,
                            edge + (thickness + 1) / 2,
                            handle.max.y,
                        ),
                        0xe3e3e3,
                    );
                }
                ui.hit(handle, Action::ScreenDrag);
            }
        }
        let (x, y) = (rect.min.x + 53, rect.max.y - 48);
        for (i, (name, color)) in [("X", 0xf34d46), ("Y", 0x8dd940), ("Z", 0x4095ff)]
            .into_iter()
            .enumerate()
        {
            let (u, v) = (view.right[i], -view.up[i]);
            if u.hypot(v) < 0.1 {
                continue;
            }
            let (a, b) = (x + (u * 31.) as i32, y + (v * 31.) as i32);
            ui.draw.line(x, y, a, b, color);
            ui.draw.line(x + 1, y + 1, a + 1, b + 1, color);
            ui.draw.text(
                x + (u * 40.) as i32 - 4,
                y + (v * 40.) as i32 + 4,
                name,
                13,
                color,
            );
        }
        ui.draw.set_clip(ui.draw.bounds);
    }
}

impl super::SLevelEditor {
    /// Load one verified external texture per sprite type and share it across the map.
    pub(super) fn load_sprites(
        &self,
        world: &UWorld,
    ) -> Vec<ue_engine::billboard::UBillboardComponent> {
        use ue_engine::billboard::UBillboardComponent;
        let mut result = Vec::new();
        let (Some(partition), Some(mounts)) = (&world.partition, &self.mounts) else {
            return result;
        };
        let mut cache = std::collections::BTreeMap::new();
        for (owner, actor) in partition.actors.iter().enumerate() {
            let Some((key, scale)) = UBillboardComponent::resource(&actor.class) else {
                continue;
            };
            let sprite = cache.entry(key).or_insert_with(|| {
                let load = || -> Result<_, String> {
                    let path = mounts
                        .resolve(key)
                        .map_err(|e| format!("Sprite mount failed: {e}"))?
                        .ok_or("No editor texture mount")?;
                    let bytes = std::fs::read(&path)
                        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
                    ue_engine::materials::texture::UTexture2D::source_png(&bytes)
                        .map(std::sync::Arc::new)
                        .map_err(|e| format!("Texture failed: {e}"))
                };
                match load() {
                    Ok(image) => Some(image),
                    Err(e) => {
                        tracing::warn!(key,reason=%e,"Skipping unavailable editor sprite");
                        None
                    }
                }
            });
            if let Some(sprite) = sprite {
                result.push(UBillboardComponent {
                    owner,
                    sprite: sprite.clone(),
                    scale,
                });
            }
        }
        tracing::info!(count = result.len(), "Loaded editor billboards");
        result
    }

    /// Paint distant sprites first so the closest actor owns overlapping hit regions.
    pub(super) fn paint_sprites(&self, ui: &mut Canvas, rect: Rect) {
        if self.camera.game_view {
            return;
        }
        let view = self.camera.view(rect, self.selected);
        let mut visible: Vec<_> = self
            .sprites
            .iter()
            .filter_map(|s| s.project(&view, &self.world).map(|(z, r)| (z, r, s)))
            .collect();
        visible.sort_by(|a, b| b.0.total_cmp(&a.0));
        let saved = ui.draw.clip;
        ui.draw.set_clip(rect);
        for (_, r, s) in visible {
            ui.draw.image(r, s.sprite.clone());
            let mut area = r;
            area.clip(rect);
            ui.hit(area, Action::Select(s.owner));
        }
        ui.draw.set_clip(saved);
    }
}
