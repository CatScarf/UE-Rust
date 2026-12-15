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
    pub realtime: bool,
    pub preview_resolution: bool,
    pub screen_percentage: Option<u32>,
    pub flags: ue_engine::FEngineShowFlags,
    pub sprite_visibility: [bool; ue_engine::billboard::FSpriteCategory::ALL.len()],
    pub last_flags: ue_engine::FEngineShowFlags,
    pub widget: super::widget::FWidget,
    pub controller: editor_viewport::FEditorCameraController,
    pub offset: [f32; 3],
    pub speed: editor_viewport::FEditorViewportCameraSpeedSettings,
    pub fixed_exposure: bool,
    pub ev100: f32,
    pub pose: Option<ue_engine::FLevelViewportInfo>,
    pub projection: ELevelViewportType,
    pub ortho: Option<([f32; 3], f32)>,
    pub frame: Option<([f32; 3], [f32; 3])>,
    pub focus: Option<([f32; 3], f32)>,
    pub aspect: std::cell::Cell<f32>,
    pub yaw: f32,
    pub tilt: f32,
    pub zoom: f32,
    pub fov_angle: f32,
    pub alignment: super::grid_alignment::UGridAlignmentSubsystem,
    pub mode: ue_engine::EViewModeIndex,
    pub buffer: ue_engine::ESceneTextureId,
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
            ortho: None,
            projection: ELevelViewportType::Perspective,
            frame: None,
            focus: None,
            aspect: std::cell::Cell::new(1.),
            yaw: 0.63,
            tilt: 0.44,
            zoom: 1.,
            fov_angle: 90.,
            game_view: false,
            realtime: false,
            preview_resolution: false,
            screen_percentage: None,
            flags: ue_engine::FEngineShowFlags::new(true),
            sprite_visibility: [true; ue_engine::billboard::FSpriteCategory::ALL.len()],
            last_flags: ue_engine::FEngineShowFlags::new(false),
            alignment: Default::default(),
            mode: Default::default(),
            buffer: Default::default(),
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
        std::mem::swap(&mut self.flags, &mut self.last_flags);
        self.game_view = enable;
    }

    /// Build the current view and decoration flags.
    pub fn view(&self, rect: Rect, selected: Option<usize>) -> FSceneView {
        let mut view = FSceneView::orbit(rect, self.yaw, self.tilt, self.zoom);
        if let Some(basis) = self.projection.basis() {
            let (center, size) = self.frame.unwrap_or(([0.; 3], [1000.; 3]));
            let location = self.ortho.map_or(center, |(location, _)| location);
            view.orthographic(basis, location, size, self.zoom);
            if let Some((_, scale)) = self.ortho {
                view.focal = scale;
            }
        } else if let Some(pose) = self.pose {
            view.perspective(pose, self.zoom);
        } else if let Some((center, size)) = self.frame {
            view.frame(center, size);
        }
        if !view.parallel {
            self.aspect
                .set(rect.width().max(1) as f32 / rect.height().max(1) as f32);
            if let Some((center, distance)) = self.focus {
                view.origin = std::array::from_fn(|i| center[i] - view.forward[i] * distance);
                view.center = [
                    (rect.min.x + rect.max.x) as f32 * 0.5,
                    (rect.min.y + rect.max.y) as f32 * 0.5,
                ];
            }
            view.focal = rect.width().max(1) as f32 * 0.5 * self.zoom
                / (self.fov_angle.to_radians() * 0.5).tan();
            for (value, d) in view.origin.iter_mut().zip(self.offset) {
                *value += d;
            }
        }
        view.grid = self.flags.grid;
        view.editor = true;
        view.sprite_visibility =
            (self.flags.billboard_sprites && !self.game_view).then_some(self.sprite_visibility);
        view.show_cameras = self.flags.cameras && !self.game_view;
        view.fog = self.flags.fog;
        view.grid_transform = self.alignment.offset();
        view.grid_size = self.widget.increments[0];
        view.mode = self.mode;
        if self.preview_resolution
            && let Some(percent) = self.screen_percentage
        {
            view.screen_percentage = percent;
        }
        view.buffer = self.buffer;
        view.mesh_edges = self.flags.mesh_edges;
        view.selected = selected.filter(|_| !self.game_view);
        view
    }

    /// Pack a linear axis tint for Slate's RGB display list.
    fn tint(rgb: [f32; 3], strength: f32) -> u32 {
        let [r, g, b] = rgb.map(|v| v * strength);
        u32::from_le_bytes(ue_core::color::FLinearColor([r, g, b, 0.]).to_bgra())
    }

    /// Project the editor axis tripod into logical viewport coordinates.
    fn draw_axes(ui: &mut Canvas, view: &FSceneView) {
        let (x, y) = (view.rect.min.x + 45, view.rect.max.y - 45);
        let axes = [
            ("X", [0.594, 0.0197, 0.]),
            ("Y", [0.1349, 0.3959, 0.]),
            ("Z", [0.0251, 0.207, 0.85]),
        ];
        let font = slate_core::font::FSlateFontInfo::NORMAL_BOLD;
        let (w, h, ascent) = ui.transform.measure("Z", font).unwrap_or((8, 16, 12));
        for (i, (name, rgb)) in axes.into_iter().enumerate() {
            let (u, v) = (view.right[i], -view.up[i]);
            if view.parallel && u == 0. && v == 0. {
                continue;
            }
            let (a, b) = ((25. * u) as i32, (25. * v) as i32);
            let (dx, dy) = if a.abs() > b.abs() { (0, 1) } else { (1, 0) };
            let shadow = Self::tint(rgb, 0.2);
            let color = Self::tint(rgb, 1.);
            ui.draw.line(x + dx, y + dy, x + a + dx, y + b + dy, shadow);
            ui.draw.line(x, y, x + a, y + b, color);
            for (offset, tint) in [(1, shadow), (0, color)] {
                let pos = Point {
                    x: x + (37. * u) as i32 - w / 2 + offset,
                    y: y + (37. * v) as i32 - h / 2 + ascent + offset,
                };
                ui.draw.styled_text(pos, name, font, tint);
            }
        }
        for (radius, value) in [(2, 0.05), (1, 0.2)] {
            ui.draw.fill(
                Rect::new(x - radius, y - radius, x + radius, y + radius),
                Self::tint([value; 3], 1.),
            );
        }
    }

    /// Choose a power-of-ten world distance near a hundred logical pixels.
    fn draw_scale_units(ui: &mut Canvas, view: &FSceneView) {
        let exponent = (100. / view.focal).log10().round() as i32;
        let span = 10_f32.powi(exponent);
        let label = match exponent {
            ..=1 => format!("{span}cm"),
            2..=4 => format!("{}m", 10_i32.pow((exponent - 2) as u32)),
            5..=7 => format!("{}km", 10_i32.pow((exponent - 5) as u32)),
            _ => format!(
                "{}e+{}km",
                10_i32.pow(((exponent - 5) % 3) as u32),
                (exponent - 5) / 3 * 3
            ),
        };
        let (x, y) = (view.rect.min.x + 130, view.rect.max.y - 45);
        let end = x + (span * view.focal) as i32;
        let color = Self::tint([0.4; 3], 1.);
        ui.draw.line(x, y, end, y, color);
        for tick in [x, end] {
            ui.draw.line(tick, y, tick, y - 3, color);
        }
        let font = slate_core::font::FSlateFontInfo::SMALL;
        let (w, h, ascent) =
            ui.transform
                .measure(&label, font)
                .unwrap_or((label.len() as i32 * 6, 12, 9));
        ui.draw.styled_text(
            Point {
                x: end - w - 3,
                y: y - h + ascent,
            },
            label,
            font,
            color,
        );
    }

    /// Reserve the GPU viewport and draw the transform handles in Slate.
    pub fn paint(
        &self,
        ui: &mut Canvas,
        rect: Rect,
        editor: &super::SLevelEditor,
        selected: Option<usize>,
    ) {
        ui.draw.set_clip(rect);
        ui.draw.viewport(rect);
        ui.hit(rect, Action::Orbit);
        let world = &editor.world;
        let view = self.view(rect, selected);
        if !editor.preview || editor.immersive() {
            if !self.game_view {
                editor.paint_capsules(ui, &view);
                if self.flags.light_radius {
                    editor.paint_local_lights(ui, &view);
                }
            }
            editor.paint_sprites(ui, rect, self);
        }
        if (world.partition.is_none()
            || world.geometry.is_some() && self.widget.mode != super::EWidgetMode::Select)
            && let Some(index) = view.selected
            && let Some(actor) = world.actors.get(index)
            && !view.hidden(world, index)
            && (actor.visible
                || world
                    .partition
                    .as_ref()
                    .is_some_and(|p| p.has_editor_primitive(index)))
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
        if !self.game_view {
            Self::draw_axes(ui, &view);
            if view.parallel {
                Self::draw_scale_units(ui, &view);
            }
        }
        ui.draw.set_clip(ui.draw.bounds);
    }
}

impl super::SLevelEditor {
    /// Query a category independently from the master billboard show flag.
    pub fn sprite_category_visible(&self, category: ue_engine::billboard::FSpriteCategory) -> bool {
        self.camera.sprite_visibility[category as usize]
    }

    /// Load one verified external texture per sprite type and share it across the map.
    pub(super) fn load_sprites(
        &self,
        world: &UWorld,
    ) -> Vec<ue_engine::billboard::FSpriteSceneProxy> {
        use ue_engine::billboard::UBillboardComponent;
        let mut result = Vec::new();
        let (Some(partition), Some(mounts)) = (&world.partition, &self.mounts) else {
            return result;
        };
        let mut cache = std::collections::BTreeMap::new();
        for (owner, actor) in partition.actors.iter().enumerate() {
            let movable = matches!(actor.class.as_str(), "PointLight" | "SpotLight")
                && partition
                    .local_lights
                    .iter()
                    .any(|l| l.owner == owner && l.movable);
            let resource = match (actor.class.as_str(), movable) {
                ("PointLight", true) => {
                    Some(("/Engine/EditorResources/LightIcons/S_LightPointMove", 0.5))
                }
                ("SpotLight", true) => {
                    Some(("/Engine/EditorResources/LightIcons/S_LightSpotMove", 0.5))
                }
                _ => UBillboardComponent::resource(&actor.class),
            };
            let Some((key, scale)) = resource else {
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
                    ue_engine::billboard::FSpriteSceneProxy::texture(&bytes)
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
            if let Some((sprite, mips)) = sprite {
                result.push(ue_engine::billboard::FSpriteSceneProxy {
                    mips: mips.clone(),
                    component: UBillboardComponent {
                        owner,
                        sprite: sprite.clone(),
                        scale,
                    },
                });
            }
        }
        tracing::info!(count = result.len(), "Loaded editor billboards");
        result
    }

    /// Depth-test the selected lights' attenuation and source geometry against the world.
    fn paint_local_lights(&self, ui: &mut Canvas, view: &FSceneView) {
        let Some(p) = &self.world.partition else {
            return;
        };
        for light in &p.local_lights {
            if view.hidden(&self.world, light.owner)
                || self.selected != Some(light.owner)
                    && !self.selection.earlier.contains(&light.owner)
            {
                continue;
            }
            let Some(pose) = p.transforms.get(light.owner) else {
                continue;
            };
            light.wire(light.world_transform(*pose), |a, b, color| {
                view.visible_line(&self.world, a, b, |x, y| {
                    ui.draw.line(x.x, x.y, y.x, y.y, color)
                });
            });
        }
    }

    /// Draw selected navigation capsules independently of billboard visibility.
    fn paint_capsules(&self, ui: &mut Canvas, view: &FSceneView) {
        let Some(partition) = &self.world.partition else {
            return;
        };
        let selected = ue_core::color::FLinearColor([0.828, 0.364, 0.003, 1.]);
        let color = u32::from_le_bytes(selected.to_bgra()) & 0xffffff;
        for capsule in &partition.capsules {
            if view.hidden(&self.world, capsule.owner)
                || self.selected != Some(capsule.owner)
                    && !self.selection.earlier.contains(&capsule.owner)
            {
                continue;
            }
            let pose = partition.transforms[capsule.owner];
            capsule.wire(pose, |a, b| {
                view.visible_line(&self.world, a, b, |p, q| {
                    ui.draw.line(p.x, p.y, q.x, q.y, color)
                });
            });
        }
    }

    /// Resolve a viewport icon to its live actor label and localized class.
    pub fn paint_sprite_legend(
        &self,
        ui: &mut Canvas,
        physical: Point,
        accepts: impl FnMut(Rect, &std::sync::Arc<slate_core::FObjectThumbnail>) -> bool,
    ) {
        if !self.show_tooltips || self.menu.is_some() || self.home.active || self.preview {
            return;
        }
        let Some(partition) = &self.world.partition else {
            return;
        };
        ui.sprite_legend(physical, accepts, |action| {
            let Action::Select(owner) = action else {
                return None;
            };
            let kind = &partition.actors.get(owner)?.class;
            let class = slate_core::app_style::FAppStyle::actor_icon_key(kind);
            Some((
                slate::Icon::Class(class),
                self.world.actors.get(owner)?.label.as_str(),
                slate_core::FText::class_name(kind),
            ))
        });
    }

    /// Paint distant sprites first so the closest actor owns overlapping hit regions.
    pub(super) fn paint_sprites(&self, ui: &mut Canvas, rect: Rect, camera: &Camera) {
        if camera.game_view || !camera.flags.billboard_sprites {
            return;
        }
        let Some(partition) = &self.world.partition else {
            return;
        };
        let view = camera.view(rect, self.selected);
        let mut visible: Vec<_> = self
            .world
            .editor_sprites
            .iter()
            .map(|p| &p.component)
            .filter_map(|s| s.project_bounds(&view, &self.world).map(|(z, r)| (z, r, s)))
            .collect();
        visible.sort_by(|a, b| b.0.total_cmp(&a.0));
        let saved = ui.draw.clip;
        ui.draw.set_clip(rect);
        if !view.depth_test_sprites()
            && let Some(level) = &partition.persistent_level
        {
            for (&owner, arrows) in &level.arrows {
                if view.hidden(&self.world, owner) {
                    continue;
                }
                let Some(&transform) = partition.transforms.get(owner) else {
                    continue;
                };
                for arrow in arrows {
                    arrow.project(transform, &view, |points| {
                        ui.draw.triangle(points, arrow.color)
                    });
                }
            }
        }
        for (depth, r, s) in visible {
            let class = &partition.actors[s.owner].class;
            let enabled = |arrow| {
                ue_engine::billboard::FSpriteCategory::for_component(class, arrow)
                    .is_none_or(|category| camera.sprite_visibility[category as usize])
            };
            if !view.depth_test_sprites()
                && enabled(true)
                && !partition
                    .persistent_level
                    .as_ref()
                    .is_some_and(|level| level.arrows.contains_key(&s.owner))
                && let Some(arrow) =
                    ue_engine::arrow::UArrowComponent::for_actor(&self.world, s.owner)
            {
                arrow.project(&view, |points| ui.draw.triangle(points, arrow.color));
            }
            if enabled(false)
                && (!r.contains(ui.pointer) || s.visible_at(&view, &self.world, ui.pointer, depth))
            {
                if view.depth_test_sprites() {
                    ui.scene_sprite(r, s.sprite.clone(), Action::Select(s.owner));
                } else if s.project(&view, &self.world).is_some() {
                    ui.sprite(r, s.sprite.clone(), Action::Select(s.owner));
                }
            }
        }
        ui.draw.set_clip(saved);
    }
}
