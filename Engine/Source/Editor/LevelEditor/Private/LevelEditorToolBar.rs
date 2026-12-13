use super::ELevelViewportType;
use super::{Action, Canvas, Panel, SLevelEditor};
use slate::{FG, Icon, MUTED, PANEL, RECESSED};
use slate_core::Rect;
use slate_core::style::FStyleColors as Style;
use ue_engine::{EViewModeIndex as Mode, mesh::EMeshView};

const MENUS: [(&str, i32); 6] = [
    ("File", 48),
    ("Edit", 97),
    ("Window", 147),
    ("Tools", 222),
    ("Build", 281),
    ("Select", 335),
];

impl SLevelEditor {
    /// Lay out the native caption controls and docked level tab.
    pub(super) fn toolbar(&self, ui: &mut Canvas, w: i32, right: i32) {
        ui.hit(Rect::new(0, 0, w, 55), Action::DragWindow);
        ui.draw
            .rounded(Rect::new(7, 7, 41, 41), Style::FOREGROUND, 17);
        ui.draw.rounded(Rect::new(9, 9, 39, 39), Style::INPUT, 15);
        ui.draw.text(17, 31, "R", 22, 0xf1f1f1);
        for (i, (label, x)) in MENUS.iter().enumerate() {
            let end = MENUS.get(i + 1).map_or(*x + 64, |(_, v)| *v);
            ui.button(
                Rect::new(*x, 0, end, 25),
                label,
                Action::Menu(i),
                self.menu == Some(i),
            );
        }
        let name = self.project.as_deref().unwrap_or("UE-Rust");
        ui.draw.set_clip(Rect::new(w - 365, 0, w - 121, 25));
        ui.draw.text(
            w - 363,
            18,
            format!("{name}   |   Unreal Editor"),
            13,
            MUTED,
        );
        ui.draw.set_clip(ui.draw.bounds);
        for (i, (label, cmd)) in [
            ("—", Action::Minimize),
            ("□", Action::Maximize),
            ("×", Action::Exit),
        ]
        .into_iter()
        .enumerate()
        {
            let x = w - 114 + i as i32 * 38;
            ui.button(Rect::new(x, 0, x + 38, 26), label, cmd, false);
        }
        ui.draw.rounded(Rect::new(48, 28, 282, 62), PANEL, 5);
        ui.icon(68, 43, Icon::Map, 0xe7a453);
        ui.draw.text(
            87,
            49,
            self.world.map_name.as_deref().unwrap_or("Untitled"),
            14,
            0xeeeeee,
        );
        ui.draw.fill(Rect::new(0, 56, w, 94), PANEL);
        self.tools(ui, w);
        ui.draw.set_clip(Rect::new(5, 100, right - 4, 138));
        self.viewport_bar(ui, right);
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Expose object creation, editing, and preview actions.
    fn tools(&self, ui: &mut Canvas, w: i32) {
        let mut x = 10;
        let actions: &[(Icon, &str, i32, Action)] = if self.session.is_some() {
            &[
                (Icon::Back, "Return to Level", 135, Action::ReturnToLevel),
                (Icon::Folder, "Content", 89, Action::Drawer),
                (Icon::Focus, "Frame Selected", 137, Action::FrameSelection),
                (Icon::Reset, "Reset View", 108, Action::ResetView),
            ]
        } else {
            &[
                (Icon::Add, "Add", 78, Action::Menu(6)),
                (Icon::Folder, "Content", 92, Action::Drawer),
                (Icon::Copy, "Duplicate", 105, Action::Duplicate),
                (Icon::Remove, "Delete", 82, Action::Remove),
                (Icon::Reset, "Reset View", 108, Action::ResetView),
            ]
        };
        for &(icon, label, width, action) in actions {
            let menu = matches!(action, Action::Menu(_));
            ui.tool(
                Rect::new(x, 61, x + width, 89),
                icon,
                label,
                action,
                menu && self.menu == Some(6),
                menu,
            );
            x += width + 5;
            ui.draw.fill(Rect::new(x, 65, x + 1, 85), Style::OUTLINE);
            x += 6;
        }
        let mid = (w / 2 - 50).max(x);
        if mid + 102 < w - 124 {
            let preview = Rect::new(mid, 61, mid + 101, 89);
            ui.draw.rounded(preview, RECESSED, 5);
            ui.tool(
                preview,
                Icon::Play,
                "Preview",
                Action::Preview,
                false,
                false,
            );
        }
        if w > x + 116 {
            ui.tool(
                Rect::new(w - 115, 61, w - 8, 89),
                Icon::Settings,
                "Settings",
                Action::Menu(9),
                self.menu == Some(9),
                true,
            );
        }
    }

    /// Draw floating controls over the live viewport.
    fn viewport_bar(&self, ui: &mut Canvas, right: i32) {
        let tool = |ui: &mut Canvas, x, w, icon, label: &str, cmd, active| {
            let r = Rect::new(x, 108, x + w, 136);
            ui.draw.rounded(r, PANEL, 5);
            ui.tool(r, icon, label, cmd, active, matches!(cmd, Action::Menu(_)));
        };
        tool(
            ui,
            14,
            129,
            Icon::Camera,
            self.camera.projection.caption(),
            Action::Menu(7),
            self.menu == Some(7),
        );
        tool(
            ui,
            148,
            134,
            Icon::Light,
            self.camera.mode.caption(),
            Action::Menu(10),
            self.menu == Some(10),
        );
        tool(
            ui,
            287,
            85,
            Icon::Eye,
            "Show",
            Action::Menu(8),
            self.menu == Some(8),
        );
        if let Some(partition) = &self.world.partition {
            let mode = self.world.geometry.as_ref().map(|s| s.mode);
            let label = if partition.runtime_bounds {
                "Runtime Bounds"
            } else {
                "Editor Bounds"
            };
            if right >= 685 {
                tool(
                    ui,
                    377,
                    151,
                    Icon::Map,
                    label,
                    Action::SwitchBounds,
                    mode.is_none(),
                );
            }
            if right >= 840 {
                tool(
                    ui,
                    532,
                    156,
                    Icon::Box,
                    "Simple Collision",
                    Action::Collision,
                    mode == Some(EMeshView::Collision),
                );
            }
            if right >= 974 {
                tool(
                    ui,
                    692,
                    128,
                    Icon::Grid,
                    "Source Mesh",
                    Action::SourceMesh,
                    mode == Some(EMeshView::Source),
                );
            }
            if let Some(scene) = &self.world.geometry
                && right >= 1200
            {
                ui.draw.rounded(Rect::new(828, 108, 1038, 136), PANEL, 5);
                ui.draw.text(
                    839,
                    127,
                    format!(
                        "{} meshes  /  {} tris",
                        scene.components.iter().flatten().count(),
                        scene.triangles()
                    ),
                    14,
                    0x8ce0d5,
                );
            }
        }
        if right >= 511 {
            tool(
                ui,
                right - 126,
                72,
                Icon::Grid,
                "Grid",
                Action::Grid,
                self.camera.grid,
            );
            tool(ui, right - 49, 32, Icon::Expand, "", Action::Preview, false);
        }
    }

    /// Route drop-down choices through the same editor command handlers.
    pub(super) fn popup(&self, ui: &mut Canvas, n: usize) {
        let (x, y) = match n {
            6 => (8, 90),
            7 => (14, 136),
            8 => (287, 136),
            10 => (148, 136),
            9 => (ui.draw.bounds.max.x - 215, 90),
            0..=5 => (MENUS[n].1, 25),
            _ => return,
        };
        let items: &[(&str, Action)] = match n {
            0 => &[("New Level", Action::New), ("Exit", Action::Exit)],
            1 if self.session.is_some() => &[
                ("Frame Selected", Action::FrameSelection),
                ("Return to Level", Action::ReturnToLevel),
            ],
            4 if self.session.is_some() => &[("Return to Level", Action::ReturnToLevel)],
            1 => &[("Duplicate", Action::Duplicate), ("Delete", Action::Remove)],
            2 => &[
                ("Content Browser", Action::Tab(Panel::Content)),
                ("Outliner", Action::Tab(Panel::Outliner)),
                ("Details", Action::Tab(Panel::Details)),
                ("Reset Layout", Action::ResetLayout),
            ],
            3 => &[
                ("Reset Camera", Action::ResetView),
                ("Full Viewport", Action::Preview),
            ],
            4 | 6 => &[
                ("Add Cube", Action::Spawn(0)),
                ("Add Column", Action::Spawn(1)),
                ("Add Platform", Action::Spawn(2)),
            ],
            5 | 7 => &[],
            10 => &[
                ("Lit", Action::ViewMode(Mode::Lit)),
                ("Unlit", Action::ViewMode(Mode::Unlit)),
                ("Lighting Only", Action::ViewMode(Mode::LightingOnly)),
                ("World Normal", Action::ViewMode(Mode::VisualizeBuffer)),
            ],
            9 => &[
                ("Toggle Panels", Action::Sidebar),
                ("Reset Layout", Action::ResetLayout),
                ("Reset View", Action::ResetView),
            ],
            8 if self.session.is_some() => &[
                ("Source Mesh", Action::SourceMesh),
                ("Simple Collision", Action::Collision),
                ("Grid", Action::Grid),
                ("Mesh Edges", Action::MeshEdges),
            ],
            _ => &[("Grid", Action::Grid), ("Mesh Edges", Action::MeshEdges)],
        };
        ui.hit(ui.draw.bounds, Action::Dismiss);
        let rows = if n == 7 {
            ELevelViewportType::VIEWS.len()
        } else if n == 5 {
            self.world.actors.len().max(1)
        } else {
            items.len()
        };
        ui.draw.rounded(
            Rect::new(x - 1, y - 1, x + 206, y + 9 + rows as i32 * 27),
            Style::INPUT,
            6,
        );
        ui.draw.rounded(
            Rect::new(x, y, x + 205, y + 8 + rows as i32 * 27),
            Style::DROPDOWN,
            5,
        );
        let mut add = |i: usize, label: &str, cmd| {
            let top = y + 4 + i as i32 * 27;
            ui.button(
                Rect::new(x + 4, top, x + 201, top + 27),
                label,
                cmd,
                cmd == Action::Projection(self.camera.projection)
                    || cmd == Action::ViewMode(self.camera.mode)
                    || (cmd == Action::MeshEdges && self.camera.mesh_edges)
                    || (cmd == Action::Grid && self.camera.grid),
            );
        };
        if n == 7 {
            for (i, view) in ELevelViewportType::VIEWS.into_iter().enumerate() {
                add(i, view.caption(), Action::Projection(view));
            }
        } else if n == 5 {
            for (i, a) in self.world.actors.iter().enumerate() {
                add(i, &a.label, Action::Select(i));
            }
        } else {
            for (i, (name, cmd)) in items.iter().enumerate() {
                add(i, name, *cmd);
            }
        }
    }

    /// Report actual backend and selection state in the lower status strip.
    pub(super) fn status(&self, ui: &mut Canvas, w: i32, y: i32) {
        ui.draw.fill(Rect::new(0, y, w, y + 30), PANEL);
        let drawer = Rect::new(5, y + 2, 165, y + 28);
        ui.draw.rounded(drawer, RECESSED, 4);
        ui.tool(
            drawer,
            Icon::Folder,
            "Content Drawer",
            Action::Drawer,
            false,
            false,
        );
        if let Some(error) = &self.error {
            ui.draw.text(184, y + 20, error, 13, 0xff9966);
            return;
        }
        let source_mode;
        let mode = if let Some(s) = &self.world.geometry
            && s.mode == EMeshView::Source
        {
            let count = s
                .components
                .iter()
                .flatten()
                .filter(|c| c.surface.as_ref().is_some_and(Result::is_ok))
                .count();
            let total = s.components.iter().flatten().count();
            let active = self
                .material
                .as_ref()
                .is_some_and(|m| m.mesh_override().is_some())
                && (0..3).any(|i| self.layout.tabs.active(i) == Some(Panel::Details));
            source_mode = if active {
                "Source geometry    •    Temporary material preview".into()
            } else {
                format!(
                    "Source geometry    •    {count}/{total} resolved surfaces    •    UV fallback"
                )
            };
            &source_mode
        } else if self.world.geometry.is_some() {
            "Simple collision    •    F to frame selection"
        } else if self.session.is_some() {
            "Read-only bounds    •    F to frame selection"
        } else {
            "Delete to remove"
        };
        let motion = if self.camera.projection == ELevelViewportType::Perspective {
            "orbit"
        } else {
            "pan"
        };
        ui.draw.text(
            184,
            y + 20,
            format!("Drag to {motion}    •    Wheel to zoom    •    {mode}"),
            13,
            MUTED,
        );
        let selection = self
            .selected
            .map_or("None", |i| self.world.actors[i].label.as_str());
        let label = if let Some(a) = self.asset.and_then(|i| self.assets().get(i)) {
            format!("Asset: {}", a.name)
        } else {
            format!(
                "Selected: {selection}     |     {} actors",
                self.world.actors.len()
            )
        };
        ui.draw.text(w - 257, y + 20, label, 13, FG);
    }
}
