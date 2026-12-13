use super::ELevelViewportType;
use super::{Action, Canvas, Panel, SLevelEditor};
use slate::{BACKGROUND, FG, Icon, PANEL, RECESSED};
use slate_core::FText;
use slate_core::Rect;
use slate_core::style::FStyleColors as Style;
use ue_engine::{EViewModeIndex as Mode, mesh::EMeshView};

const MENUS: [(usize, &str, i32, &str, &str); 9] = [
    (0, "File", 48, "MainMenu", "FileMenu"),
    (1, "Edit", 97, "MainMenu", "EditMenu"),
    (2, "Window", 147, "MainMenu", "WindowMenu"),
    (3, "Tools", 222, "MainMenu", "ToolsMenu"),
    (4, "Build", 281, "LevelEditorMenu", "BuildMenu"),
    (
        12,
        "Platforms",
        335,
        "FTurnkeySupportModule",
        "PlatformMenu",
    ),
    (5, "Select", 416, "LevelEditorMenu", "SelectMenu"),
    (
        13,
        "Actor",
        479,
        "LevelViewportContextMenu",
        "ActorContextMenuTitle",
    ),
    (14, "Help", 535, "MainMenu", "HelpMenu"),
];

impl SLevelEditor {
    /// Share caption spacing between localized labels and their popup anchors.
    fn menu_left(index: usize) -> i32 {
        if slate_core::FTextLocalizationManager::current()
            .is_some_and(|m| m.culture.name.starts_with("zh"))
        {
            62 + 51 * index as i32 + if index > 7 { 5 } else { 0 }
        } else {
            MENUS[index].2
        }
    }

    /// Lay out the native caption controls and docked level tab.
    pub(super) fn toolbar(&self, ui: &mut Canvas, w: i32, right: i32) {
        ui.hit(Rect::new(0, 0, w, 55), Action::DragWindow);
        ui.draw
            .rounded(Rect::new(7, 7, 41, 41), Style::FOREGROUND, 17);
        ui.draw.rounded(Rect::new(9, 9, 39, 39), Style::INPUT, 15);
        ui.draw.text(17, 31, "R", 22, 0xf1f1f1);
        for (i, &(id, source, _, ns, key)) in MENUS.iter().enumerate() {
            let label = FText::localized(ns, key, source);
            let x = Self::menu_left(i);
            let end = if i + 1 < MENUS.len() {
                Self::menu_left(i + 1)
            } else {
                x + 54
            };
            if end > w - 120 {
                break;
            }
            ui.button(
                Rect::new(x, 2, end, 27),
                label,
                Action::Menu(id),
                self.menu == Some(id),
            );
        }
        let name = self.project.as_deref().unwrap_or("UE-Rust");
        ui.draw.set_clip(Rect::new(w - 365, 0, w - 121, 25));
        ui.draw.text(w - 280, 20, name, 14, FG);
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
        let start = if self.project.is_some() {
            ui.tool(
                Rect::new(68, 29, 100, 58),
                Icon::Home,
                "",
                Action::ResetView,
                false,
                false,
            );
            102
        } else {
            48
        };
        ui.draw
            .rounded(Rect::new(start, 28, start + 210, 63), PANEL, 5);
        let peak = |x, y| slate_core::Point { x: start + x, y };
        ui.draw
            .triangle([peak(8, 50), peak(14, 37), peak(20, 50)], 0xe7a453);
        ui.draw
            .triangle([peak(15, 50), peak(20, 40), peak(24, 50)], 0xf39911);
        ui.draw.text(
            start + 33,
            49,
            self.world.map_name.as_deref().unwrap_or("Untitled"),
            14,
            0xeeeeee,
        );
        ui.draw.fill(Rect::new(3, 59, w - 3, 99), PANEL);
        self.tools(ui, w);
        ui.draw.set_clip(Rect::new(5, 100, right - 4, 138));
        if self.project.is_some() {
            self.project_bar(ui, right);
            ui.draw.set_clip(ui.draw.bounds);
            return;
        }
        self.viewport_bar(ui, right);
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Expose object creation, editing, and preview actions.
    fn tools(&self, ui: &mut Canvas, w: i32) {
        if self.project.is_some() && self.session.is_some() {
            self.project_tools(ui, w);
            return;
        }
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
                FText::localized("UnrealEd", "Preview", "Preview"),
                Action::Preview,
                false,
                false,
            );
        }
        if w > x + 116 {
            ui.tool(
                Rect::new(w - 115, 61, w - 8, 89),
                Icon::Settings,
                FText::localized("LevelEditorToolBar", "QuickSettingsCombo", "Settings"),
                Action::Menu(9),
                self.menu == Some(9),
                true,
            );
        }
    }

    /// Keep project navigation and viewport commands grouped around the mode switcher.
    fn project_tools(&self, ui: &mut Canvas, w: i32) {
        let command = |ui: &mut Canvas, x, width, icon, title: &str, action| {
            let menu = matches!(action, Action::Menu(_));
            ui.tool(
                Rect::new(x, 64, x + width, 93),
                icon,
                title,
                action,
                menu && Some(action) == self.menu.map(Action::Menu),
                menu,
            );
        };
        ui.icon(29, 78, Icon::Save, 0x929292);
        command(ui, 52, 40, Icon::Browse, "", Action::Drawer);
        for x in [99, 241, 484] {
            ui.draw.fill(Rect::new(x, 59, x + 2, 98), BACKGROUND);
        }
        ui.draw
            .rounded(Rect::new(115, 64, 227, 93), Style::DROPDOWN, 4);
        ui.draw
            .rounded(Rect::new(116, 65, 226, 92), Style::INPUT, 4);
        command(
            ui,
            116,
            110,
            Icon::Arrow,
            FText::localized(
                "UICommands.EditorViewportCommands",
                "SelectMode",
                "Select Mode",
            ),
            Action::Menu(5),
        );
        command(ui, 257, 44, Icon::Box, "", Action::Menu(11));
        ui.icon(277, 83, Icon::Add, Style::ACCENT_GREEN);
        ui.icon(327, 78, Icon::Blueprint, 0x888888);
        command(ui, 368, 44, Icon::Cinematic, "", Action::Menu(16));
        command(ui, 421, 34, Icon::Panels, "", Action::Menu(12));
        command(ui, 454, 22, Icon::More, "", Action::Menu(9));
        if w > 645 {
            ui.draw
                .rounded(Rect::new(499, 64, 641, 93), Style::DROPDOWN, 5);
            command(ui, 500, 32, Icon::Play, "", Action::Preview);
            for (x, icon) in [(546, Icon::Pause), (573, Icon::Stop), (601, Icon::Eject)] {
                ui.icon(x, 78, icon, 0x787878);
            }
            ui.draw.fill(Rect::new(617, 65, 619, 92), PANEL);
            command(ui, 619, 21, Icon::More, "", Action::Menu(14));
        }
    }

    pub(super) const SNAP_VALUES: [[f32; 6]; 3] = [
        [1., 5., 10., 50., 100., 500.],
        [5., 10., 15., 30., 45., 90.],
        [0.03125, 0.0625, 0.125, 0.25, 0.5, 1.],
    ];

    /// Reserve a separate toolbar above the scene so widgets never hide picked geometry.
    fn project_bar(&self, ui: &mut Canvas, right: i32) {
        let limit = right - 4;
        ui.draw.fill(Rect::new(7, 105, limit, 137), PANEL);
        ui.draw.fill(Rect::new(7, 136, limit, 137), slate::ACCENT);
        let tool = |ui: &mut Canvas, x, width, icon, label: &str, cmd, active| {
            let r = Rect::new(x, 109, x + width, 133);
            let menu = matches!(cmd, Action::Menu(_));
            if menu {
                ui.draw.rounded(r, Style::DROPDOWN, 4);
            }
            ui.tool(
                r,
                icon,
                label,
                cmd,
                active || menu && self.menu.map(Action::Menu) == Some(cmd),
                menu,
            );
        };
        use super::EWidgetMode as Mode;
        let widget = &self.camera.widget;
        tool(ui, 15, 38, Icon::Box, "", Action::Menu(5), false);
        for (i, (icon, mode)) in [
            (Icon::Arrow, Mode::Select),
            (Icon::Move, Mode::Translate),
            (Icon::Rotate, Mode::Rotate),
            (Icon::Scale, Mode::Scale),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 58 + i as i32 * 24;
            let rect = Rect::new(x, 109, x + 23, 133);
            ui.hit(rect, Action::Widget(mode));
            if rect.contains(ui.pointer) {
                ui.draw.rounded(rect, Style::HOVER, 4);
            }
            ui.icon(
                x + 11,
                121,
                icon,
                if widget.mode == mode { 0x00bcff } else { FG },
            );
        }
        ui.draw.fill(Rect::new(157, 109, 158, 133), Style::OUTLINE);
        tool(
            ui,
            161,
            24,
            Icon::World,
            "",
            Action::LocalAxes,
            widget.local,
        );
        tool(ui, 184, 18, Icon::More, "", Action::Menu(11), false);
        let left = limit - 426;
        if left >= 570 {
            tool(ui, 222, 38, Icon::Magnet, "", Action::Menu(17), false);
            tool(ui, 264, 48, Icon::Focus, "", Action::Menu(8), false);
            for (i, (x, width, icon)) in [
                (317, 61, Icon::Grid),
                (378, 64, Icon::Rotate),
                (444, 73, Icon::Scale),
            ]
            .into_iter()
            .enumerate()
            {
                ui.hit(Rect::new(x, 109, x + 25, 133), Action::Snap(i));
                ui.icon(
                    x + 12,
                    121,
                    icon,
                    if widget.snapping[i] { 0x00bcff } else { FG },
                );
                let suffix = if i == 1 { "°" } else { "" };
                ui.draw.text(
                    x + 29,
                    125,
                    format!("{}{suffix}", widget.increments[i]),
                    13,
                    FG,
                );
                ui.hit(Rect::new(x + 25, 109, x + width, 133), Action::Menu(17 + i));
                ui.draw.text(x + width - 11, 125, "⌄", 11, FG);
            }
            ui.draw.fill(Rect::new(519, 109, 520, 133), Style::OUTLINE);
            tool(ui, 525, 39, Icon::Focus, "", Action::Menu(13), false);
        }
        if left >= 214 {
            tool(
                ui,
                left,
                69,
                Icon::Camera,
                self.camera.projection.caption(),
                Action::Menu(7),
                false,
            );
            tool(
                ui,
                left + 74,
                48,
                Icon::Camera,
                format!("{:.2}", self.camera_speed())
                    .trim_end_matches('0')
                    .trim_end_matches('.'),
                Action::Menu(15),
                false,
            );
            tool(
                ui,
                left + 126,
                69,
                Icon::Light,
                self.camera.mode.caption(),
                Action::Menu(10),
                false,
            );
            tool(ui, left + 202, 38, Icon::Eye, "", Action::Menu(8), false);
            tool(ui, left + 247, 38, Icon::Timer, "", Action::Menu(12), false);
            tool(
                ui,
                left + 291,
                25,
                Icon::Grid,
                "",
                Action::Grid,
                self.camera.grid,
            );
            tool(
                ui,
                left + 323,
                38,
                Icon::Settings,
                "",
                Action::Menu(9),
                false,
            );
            tool(ui, left + 368, 22, Icon::More, "", Action::Menu(11), false);
            tool(ui, left + 391, 32, Icon::Panels, "", Action::Sidebar, false);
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
            FText::localized("UnrealEdViewportToolbar", "ShowSubmenuLabel", "Show"),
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
        if right >= 1270 || (self.world.partition.is_none() && right >= 610) {
            tool(
                ui,
                right - 225,
                94,
                Icon::Camera,
                &format!("{:.2}", self.camera_speed()),
                Action::Menu(15),
                self.menu == Some(15),
            );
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

    pub(super) const SPEED_TRACK: i32 = 180;

    /// Draw camera speed controls using the same range as the wheel and flight controller.
    fn speed_popup(&self, ui: &mut Canvas, x: i32, y: i32) {
        ui.hit(ui.draw.bounds, Action::Dismiss);
        ui.draw
            .rounded(Rect::new(x, y, x + 208, y + 92), Style::DROPDOWN, 5);
        ui.draw.text(
            x + 12,
            y + 21,
            format!("Camera Speed   {:.3}", self.camera_speed()),
            14,
            FG,
        );
        let left = x + 14;
        let thumb =
            left + (self.camera.speed.relative_ui() * Self::SPEED_TRACK as f32).round() as i32;
        ui.draw.fill(
            Rect::new(left, y + 38, left + Self::SPEED_TRACK, y + 41),
            Style::INPUT,
        );
        ui.draw
            .fill(Rect::new(left, y + 38, thumb, y + 41), slate::ACCENT);
        ui.draw.rounded(
            Rect::new(thumb - 4, y + 31, thumb + 5, y + 48),
            Style::FOREGROUND,
            3,
        );
        ui.hit(
            Rect::new(left - 5, y + 27, left + Self::SPEED_TRACK + 6, y + 53),
            Action::SpeedSlider(left),
        );
        ui.button(
            Rect::new(x + 8, y + 56, x + 47, y + 84),
            "−",
            Action::SpeedStep(-1),
            false,
        );
        ui.button(
            Rect::new(x + 51, y + 56, x + 157, y + 84),
            "Reset",
            Action::SpeedReset,
            false,
        );
        ui.button(
            Rect::new(x + 161, y + 56, x + 200, y + 84),
            "+",
            Action::SpeedStep(1),
            false,
        );
    }

    /// Route drop-down choices through the same editor command handlers.
    pub(super) fn popup(&self, ui: &mut Canvas, n: usize) {
        let viewport = self
            .layout
            .geometry(ui.draw.bounds.width(), ui.draw.bounds.height())
            .viewport;
        if (17..=19).contains(&n) {
            let axis = n - 17;
            let x = [317, 378, 444][axis];
            ui.hit(ui.draw.bounds, Action::Dismiss);
            ui.draw
                .rounded(Rect::new(x, 135, x + 135, 303), Style::DROPDOWN, 4);
            for (i, v) in Self::SNAP_VALUES[axis].iter().enumerate() {
                let y = 139 + i as i32 * 26;
                ui.button(
                    Rect::new(x + 4, y, x + 131, y + 26),
                    &v.to_string(),
                    Action::SnapSize(axis, i),
                    *v == self.camera.widget.increments[axis],
                );
            }
            return;
        }
        if n == 16 {
            let x = if self.project.is_some() {
                (viewport.max.x - 385).max(0)
            } else {
                14
            };
            let top = 136;
            let bounds = ui.draw.bounds;
            ui.hit(bounds, Action::Dismiss);
            ui.draw
                .rounded(Rect::new(x, top, x + 252, top + 282), Style::DROPDOWN, 5);
            for (i, slot) in self.world.bookmarks.iter().enumerate() {
                let y = top + 5 + i as i32 * 27;
                if slot.is_some() {
                    ui.button(
                        Rect::new(x + 4, y, x + 116, y + 26),
                        &format!("Bookmark {i}"),
                        Action::JumpBookmark(i),
                        false,
                    );
                    ui.button(
                        Rect::new(x + 180, y, x + 247, y + 26),
                        "Clear",
                        Action::ClearBookmark(i),
                        false,
                    );
                } else {
                    ui.draw.text(x + 14, y + 18, format!("{i}    —"), 14, FG);
                }
                if self.camera.projection == ELevelViewportType::Perspective {
                    ui.button(
                        Rect::new(x + 118, y, x + 178, y + 26),
                        "Set",
                        Action::SetBookmark(i, bounds),
                        false,
                    );
                }
            }
            return;
        }
        if n == 15 {
            let left = viewport.max.x - if self.project.is_some() { 352 } else { 225 };
            self.speed_popup(ui, left.max(0), 136);
            return;
        }
        let (x, y) = match n {
            5 if self.session.is_some() => (112, 94),
            11 => (252, 94),
            7 if self.project.is_some() => (viewport.max.x - 426, 134),
            10 if self.project.is_some() => (viewport.max.x - 300, 134),
            8 if self.project.is_some() => ((viewport.max.x - 205).max(0), 134),
            9 if self.session.is_some() => (410, 94),
            6 => (8, 90),
            7 => (14, 136),
            8 => (287, 136),
            10 => (148, 136),
            9 => (ui.draw.bounds.max.x - 215, 90),
            _ => match MENUS.iter().position(|v| v.0 == n) {
                Some(i) => (Self::menu_left(i), 25),
                None => return,
            },
        };
        let items: &[(&str, Action)] = match n {
            0 => &[("New Level", Action::New), ("Exit", Action::Exit)],
            1 if self.session.is_some() => &[
                ("Undo    Ctrl+Z", Action::Undo),
                ("Redo    Ctrl+Y", Action::Redo),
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
            11 => &[
                ("Return to Level", Action::ReturnToLevel),
                ("Switch Bounds", Action::SwitchBounds),
                ("Simple Collision", Action::Collision),
                ("Source Mesh", Action::SourceMesh),
            ],
            12 => &[
                ("Platform Information", Action::PlatformInfo),
                ("Output Log", Action::OutputLog),
            ],
            13 => &[
                ("Previous Actor", Action::PreviousActor),
                ("Next Actor", Action::NextActor),
                ("Frame Selected", Action::FrameSelection),
                ("Select None", Action::SelectNone),
            ],
            14 => &[
                ("Keyboard Shortcuts", Action::Shortcuts),
                ("Output Log", Action::OutputLog),
            ],
            5 | 7 => &[],
            10 => &[
                ("Lit", Action::ViewMode(Mode::Lit)),
                ("Unlit", Action::ViewMode(Mode::Unlit)),
                ("Lighting Only", Action::ViewMode(Mode::LightingOnly)),
                ("World Normal", Action::ViewMode(Mode::VisualizeBuffer)),
                ("Game Settings", Action::GameExposure),
                ("EV100", Action::ExposureStep(0)),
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
        let (start, count) = self.actor_menu(ui.draw.bounds.height());
        let rows = if n == 7 {
            ELevelViewportType::VIEWS.len() + 1
        } else if n == 5 {
            count.max(1)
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
            let label = match cmd {
                Action::Tab(tab) => slate::SDockTab::label(tab).1,
                Action::ViewMode(mode) => mode.caption(),
                Action::New => FText::localized("NewLevelDialog", "WindowHeader", "New Level"),
                Action::Exit => FText::localized("FMainFrameModule", "Exit", "Exit"),
                Action::Duplicate => {
                    FText::localized("UICommands.GenericCommands", "Duplicate", "Duplicate")
                }
                Action::Remove => {
                    FText::localized("UICommands.GenericCommands", "Delete", "Delete")
                }
                Action::MeshEdges => {
                    FText::localized("UnrealEdViewportToolbar", "ViewMenuMeshEdges", "Mesh edges")
                }
                Action::FrameSelection => FText::localized(
                    "UICommands.EditorViewportCommands",
                    "FocusViewportToSelection",
                    "Frame Selected",
                ),
                Action::OutputLog => {
                    FText::localized("StatusBar", "StatusBar_OutputLogButton", "Output Log")
                }
                _ => label,
            };
            let top = y + 4 + i as i32 * 27;
            if cmd == Action::ExposureStep(0) {
                ui.button(
                    Rect::new(x + 4, top, x + 38, top + 27),
                    "−",
                    Action::ExposureStep(-1),
                    false,
                );
                ui.button(
                    Rect::new(x + 167, top, x + 201, top + 27),
                    "+",
                    Action::ExposureStep(1),
                    false,
                );
                ui.draw.text(
                    x + 48,
                    top + 19,
                    format!("EV100    {:.1}", self.camera.ev100),
                    14,
                    FG,
                );
                return;
            }
            ui.button(
                Rect::new(x + 4, top, x + 201, top + 27),
                label,
                cmd,
                cmd == Action::Projection(self.camera.projection)
                    || cmd == Action::ViewMode(self.camera.mode)
                    || (cmd == Action::GameExposure && !self.camera.fixed_exposure)
                    || (cmd == Action::MeshEdges && self.camera.mesh_edges)
                    || (cmd == Action::Grid && self.camera.grid),
            );
        };
        if n == 7 {
            for (i, view) in ELevelViewportType::VIEWS.into_iter().enumerate() {
                add(i, view.caption(), Action::Projection(view));
            }
            add(
                ELevelViewportType::VIEWS.len(),
                "Bookmarks",
                Action::Menu(16),
            );
        } else if n == 5 {
            for (i, a) in self.world.actors.iter().skip(start).take(count).enumerate() {
                add(i, &a.label, Action::Select(i + start));
            }
        } else {
            for (i, (name, cmd)) in items.iter().enumerate() {
                add(i, name, *cmd);
            }
        }
    }

    /// Show the live selection and current viewport representation alongside the console.
    pub(super) fn status(&self, ui: &mut Canvas) {
        let summary = self
            .selected
            .and_then(|i| self.world.actors.get(i))
            .map_or("", |a| a.label.as_str());
        let message = self.error.as_deref().unwrap_or("");
        self.status_bar.paint(
            ui,
            [
                Action::Drawer,
                Action::OutputLog,
                Action::Console,
                Action::ClearCommand,
                Action::ClearLog,
                Action::PlatformInfo,
            ],
            message,
            summary,
            self.project.as_ref().map(|_| self.world.modified),
        );
    }
}
