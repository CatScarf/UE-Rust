use super::{Action, Canvas, Panel, SLevelEditor};
use slate::{ACCENT, FG, HEADER, MUTED, PANEL, RECESSED};
use slate_core::Rect;
use ue_engine::mesh::EMeshView;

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
        ui.draw.fill(Rect::new(9, 8, 40, 39), HEADER);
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
        ui.draw
            .text(w - 303, 18, "UE-Rust    |    Unreal Editor", 13, MUTED);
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
        ui.draw.fill(Rect::new(48, 28, 282, 57), PANEL);
        ui.draw.text(61, 49, "◆", 14, 0xe7a453);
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
        let mut x = 8;
        let commands: &[(&str, i32, Action)] = if self.session.is_some() {
            &[
                ("←   Return to Level", 147, Action::ReturnToLevel),
                ("Content Drawer", 130, Action::Drawer),
                ("Frame Selected    F", 148, Action::FrameSelection),
                ("Reset View", 104, Action::ResetView),
            ]
        } else {
            &[
                ("+   Add   ▾", 97, Action::Menu(6)),
                ("Content Drawer", 130, Action::Drawer),
                ("Duplicate", 94, Action::Duplicate),
                ("Delete", 74, Action::Remove),
                ("Reset View", 104, Action::ResetView),
            ]
        };
        for &(label, width, cmd) in commands {
            ui.button(Rect::new(x, 60, x + width, 90), label, cmd, false);
            x += width + 3;
            ui.draw.fill(Rect::new(x, 64, x + 1, 86), 0x424242);
            x += 7;
        }
        let mid = (w / 2 - 47).max(x);
        ui.draw.fill(Rect::new(mid, 60, mid + 110, 90), RECESSED);
        ui.draw.text(mid + 9, 80, "▶", 15, 0x58d280);
        ui.button(
            Rect::new(mid + 27, 60, mid + 110, 90),
            "Preview",
            Action::Preview,
            false,
        );
        ui.button(
            Rect::new(w - 132, 60, w - 6, 90),
            "Toggle Panels",
            Action::Sidebar,
            false,
        );
    }

    /// Draw floating controls over the live viewport.
    fn viewport_bar(&self, ui: &mut Canvas, right: i32) {
        if let Some(partition) = &self.world.partition {
            let area = Rect::new(300, 108, (right - 110).min(579), 135);
            let label = if partition.runtime_bounds {
                "Runtime"
            } else {
                "Editor"
            };
            ui.draw.fill(area, 0x262b30);
            ui.button(
                area,
                &format!("World Partition    /    {label} Bounds    ⇄"),
                Action::SwitchBounds,
                false,
            );
            let toggle = Rect::new(585, 108, (right - 110).min(735), 135);
            ui.draw.fill(toggle, 0x262b30);
            let mode = self.world.geometry.as_ref().map(|s| s.mode);
            ui.button(
                toggle,
                "Simple Collision",
                Action::Collision,
                mode == Some(EMeshView::Collision),
            );
            if right >= 975 {
                let source = Rect::new(741, 108, 860, 135);
                ui.draw.fill(source, 0x262b30);
                ui.button(
                    source,
                    "Source Mesh",
                    Action::SourceMesh,
                    mode == Some(EMeshView::Source),
                );
            }
            if let Some(scene) = &self.world.geometry
                && right >= 1190
            {
                ui.draw.fill(Rect::new(866, 108, 1074, 135), 0x262b30);
                ui.draw.text(
                    877,
                    126,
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
        for (x, w, label, cmd) in [
            (14, 110, "Perspective  ▾", Action::Menu(7)),
            (
                130,
                73,
                if self.camera.lit {
                    "Lit   ▾"
                } else {
                    "Unlit   ▾"
                },
                Action::Lighting,
            ),
            (209, 85, "Show   ▾", Action::Menu(8)),
            (
                right - 105,
                90,
                if self.camera.grid {
                    "Grid   On"
                } else {
                    "Grid   Off"
                },
                Action::Grid,
            ),
        ] {
            ui.draw.fill(Rect::new(x, 108, x + w, 135), 0x262b30);
            ui.button(Rect::new(x, 108, x + w, 135), label, cmd, false);
        }
    }

    /// Route drop-down choices through the same editor command handlers.
    pub(super) fn popup(&self, ui: &mut Canvas, n: usize) {
        let (x, y) = match n {
            6 => (8, 90),
            7 => (14, 136),
            8 => (209, 136),
            _ => (MENUS[n].1, 25),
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
            3 | 7 => &[
                ("Reset Camera", Action::ResetView),
                ("Full Viewport", Action::Preview),
            ],
            4 | 6 => &[
                ("Add Cube", Action::Spawn(0)),
                ("Add Column", Action::Spawn(1)),
                ("Add Platform", Action::Spawn(2)),
            ],
            5 => &[],
            8 if self.session.is_some() => &[
                ("Source Mesh", Action::SourceMesh),
                ("Simple Collision", Action::Collision),
                ("Toggle Grid", Action::Grid),
                ("Toggle Lighting", Action::Lighting),
            ],
            _ => &[
                ("Toggle Grid", Action::Grid),
                ("Toggle Lighting", Action::Lighting),
            ],
        };
        ui.hit(ui.draw.bounds, Action::Dismiss);
        let rows = if n == 5 {
            self.world.actors.len().max(1)
        } else {
            items.len()
        };
        ui.draw
            .fill(Rect::new(x, y, x + 205, y + 8 + rows as i32 * 27), 0x383838);
        let mut add = |i: usize, label: &str, cmd| {
            let top = y + 4 + i as i32 * 27;
            ui.button(Rect::new(x + 4, top, x + 201, top + 27), label, cmd, false);
        };
        if n == 5 {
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
        ui.draw.fill(Rect::new(4, y + 3, 167, y + 27), RECESSED);
        ui.draw.text(13, y + 20, "▣", 15, ACCENT);
        ui.button(
            Rect::new(30, y + 2, 167, y + 28),
            "Content Drawer",
            Action::Drawer,
            false,
        );
        if let Some(error) = &self.error {
            ui.draw.text(184, y + 20, error, 13, 0xff9966);
            return;
        }
        let mode = if self
            .world
            .geometry
            .as_ref()
            .is_some_and(|s| s.mode == EMeshView::Source)
        {
            "Source geometry    •    UV0 checker    •    F to frame"
        } else if self.world.geometry.is_some() {
            "Simple collision    •    F to frame selection"
        } else if self.session.is_some() {
            "Read-only bounds    •    F to frame selection"
        } else {
            "Delete to remove"
        };
        ui.draw.text(
            184,
            y + 20,
            format!("Drag to orbit    •    Wheel to zoom    •    {mode}"),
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
