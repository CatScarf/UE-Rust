use super::ELevelViewportType;
use super::{Action, Canvas, Panel, SLevelEditor};
use slate::{FG, Icon, PANEL};
use slate_core::FText;
use slate_core::Rect;
use slate_core::style::FStyleColors as Style;
use ue_engine::{EViewModeIndex as Mode, mesh::EMeshView};

use slate_core::font::FSlateFontInfo;
use slate_core::layout::{FMargin, SHorizontalBox, Slot};

const MENUS: [(usize, &str, &str, &str); 9] = [
    (0, "File", "MainMenu", "FileMenu"),
    (1, "Edit", "MainMenu", "EditMenu"),
    (2, "Window", "MainMenu", "WindowMenu"),
    (3, "Tools", "MainMenu", "ToolsMenu"),
    (4, "Build", "LevelEditorMenu", "BuildMenu"),
    (12, "Platforms", "FTurnkeySupportModule", "PlatformMenu"),
    (5, "Select", "LevelEditorMenu", "SelectMenu"),
    (
        13,
        "Actor",
        "LevelViewportContextMenu",
        "ActorContextMenuTitle",
    ),
    (14, "Help", "MainMenu", "HelpMenu"),
];

impl SLevelEditor {
    const MENU_PADDING: FMargin = FMargin::symmetric(12, 4);
    const APP_PADDING: FMargin = FMargin::symmetric(5, 5);

    /// Measure the application brush and its surrounding title bar margins.
    fn app_extent() -> i32 {
        let app = slate_core::app_style::FAppStyle::brush("AppIcon").map_or(0, |b| b.size);
        app + Self::APP_PADDING.left + Self::APP_PADDING.right
    }

    /// Compute the menu geometry from the active culture and the title bar's leading brush.
    fn menu_slots(title: Rect, transform: slate_core::FSlateLayoutTransform) -> Vec<Rect> {
        let x = title.min.x + Self::app_extent();
        let slots = MENUS.map(|(_, source, ns, key)| {
            let text = FText::localized(ns, key, source);
            let (width, height, _) = transform
                .measure(text, FSlateFontInfo::NORMAL)
                .unwrap_or_default();
            let mut slot = Slot::auto(width, height);
            slot.padding = Self::MENU_PADDING;
            let size = slot.compute_desired_size();
            Slot::auto(size.x, size.y)
        });
        SHorizontalBox::on_arrange_children(
            Rect::new(x, title.min.y, title.max.x, title.max.y),
            &slots,
        )
    }

    /// Lay out the native caption controls and docked level tab.
    pub(super) fn toolbar(&self, ui: &mut Canvas, g: &super::layout::Geometry) {
        let w = ui.draw.bounds.width();
        let right = g.viewport.max.x + 4;
        let project = self.project.is_some();
        let title_bar = if project {
            g.title
        } else {
            Rect::new(0, 0, w, 23)
        };
        ui.hit(
            Rect::new(
                0,
                0,
                w,
                if project {
                    g.major.max.y
                } else {
                    Self::app_extent()
                },
            ),
            Action::DragWindow,
        );
        if let Some(brush) = slate_core::app_style::FAppStyle::brush("AppIcon") {
            let p = Self::APP_PADDING;
            ui.icon(
                title_bar.min.x + p.left + brush.size / 2,
                title_bar.min.y + p.top + brush.size / 2,
                Icon::AppIcon,
                0xffffff,
            );
        }
        let menus = Self::menu_slots(title_bar, ui.transform);
        for ((id, source, ns, key), &rect) in MENUS.into_iter().zip(&menus) {
            if rect.max.x > w - 3 * 42 {
                break;
            }
            let label = FText::localized(ns, key, source);
            ui.hit(rect, Action::Menu(id));
            let hover = rect.contains(ui.pointer);
            if self.menu == Some(id) || hover {
                ui.draw.fill(
                    rect,
                    if self.menu == Some(id) {
                        Style::PRIMARY
                    } else {
                        Style::HOVER
                    },
                );
            }
            ui.label(
                Self::MENU_PADDING.inset(rect),
                label,
                FSlateFontInfo::NORMAL,
                if hover { 0xffffff } else { FG },
            );
        }
        let name = self.project.as_deref().unwrap_or("UE-Rust");
        let controls = [
            ("Window.Minimize", Action::Minimize, "—"),
            ("Window.Maximize", Action::Maximize, "□"),
            ("Window.Close", Action::Exit, "×"),
        ];
        let mut caption = Slot::fill(1);
        caption.horizontal = slate_core::layout::Align::End;
        caption.desired.x = ui
            .transform
            .measure(name, FSlateFontInfo::NORMAL)
            .map_or(0, |m| m.0);
        caption.padding = Self::MENU_PADDING;
        let button = Slot::auto(42, 23);
        let title =
            SHorizontalBox::on_arrange_children(title_bar, &[caption, button, button, button]);
        if title[0].min.x >= menus[MENUS.len() - 1].max.x {
            ui.label(title[0], name, FSlateFontInfo::NORMAL, FG);
        }
        for ((key, cmd, label), &r) in controls.into_iter().zip(&title[1..]) {
            if std::env::var_os("UE_ENGINE_DIR").is_some_and(|s| !s.is_empty())
                && let Some(brush) = slate_core::app_style::FAppStyle::brush(key)
            {
                ui.hit(r, cmd);
                let tint = if r.contains(ui.pointer) { 0xffffff } else { FG };
                ui.draw.elements.push((
                    ui.draw.clip,
                    slate_core::FSlateDrawElement::Brush(r, brush, tint),
                ));
            } else {
                ui.button(r, label, cmd, false);
            }
        }
        type Stack = slate::SDockingTabStack<Panel>;
        let label = self.world.map_name.as_deref().unwrap_or("Untitled");
        if project {
            let leading = Slot::auto(Stack::window_margin_for_chromes().left, 0);
            let mut home = Slot::auto(Stack::UNLABELED_WIDTH, Stack::MAJOR_HEIGHT);
            home.padding.right = Stack::GAP;
            let tabs = SHorizontalBox::on_arrange_children(
                g.major,
                &[
                    leading,
                    home,
                    Slot::auto(Stack::MAJOR_WIDTH, Stack::MAJOR_HEIGHT),
                ],
            );
            ui.tool(tabs[1], Icon::Home, "", Action::ResetView, false, false);
            Stack::paint_major(ui, tabs[2], Icon::LevelTab, label, 0xe7a453);
            ui.draw.fill(g.tools, PANEL);
            if self.session.is_some() {
                self.project_tools(ui, g.tools);
            } else {
                self.tools(ui, g.tools);
            }
            ui.draw.set_clip(g.viewport_tools);
            self.project_bar(ui, g.viewport_tools);
            ui.draw.set_clip(ui.draw.bounds);
            return;
        }
        Stack::paint_major(
            ui,
            Rect::new(48, 28, 48 + Stack::MAJOR_WIDTH, 28 + Stack::MAJOR_HEIGHT),
            Icon::LevelTab,
            label,
            0xe7a453,
        );
        let strip = Rect::new(3, 59, w - 3, 59 + slate::FToolBarStyle::SLIM.row_height());
        ui.draw.fill(strip, PANEL);
        self.tools(ui, strip);
        ui.draw.set_clip(Rect::new(5, 100, right - 4, 138));
        self.viewport_bar(ui, right);
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Expose object creation, editing, and preview actions.
    fn tools(&self, ui: &mut Canvas, rect: Rect) {
        let mut bar = slate::SMultiBoxWidget::new(slate::FToolBarStyle::SLIM, ui.transform);
        let actions: &[(Icon, &str, Action)] = if self.session.is_some() {
            &[
                (Icon::Back, "Return to Level", Action::ReturnToLevel),
                (Icon::Folder, "Content", Action::Drawer),
                (Icon::Focus, "Frame Selected", Action::FrameSelection),
                (Icon::Reset, "Reset View", Action::ResetView),
            ]
        } else {
            &[
                (Icon::Add, "Add", Action::Menu(6)),
                (Icon::Folder, "Content", Action::Drawer),
                (Icon::Copy, "Duplicate", Action::Duplicate),
                (Icon::Remove, "Delete", Action::Remove),
                (Icon::Reset, "Reset View", Action::ResetView),
            ]
        };
        for &(icon, label, action) in actions {
            let menu = matches!(action, Action::Menu(_));
            bar.button(
                Some(icon),
                label,
                Some(action),
                menu,
                menu && self.menu == Some(6),
            );
        }
        bar.divider(true);
        bar.button(
            Some(Icon::Play),
            FText::localized("UnrealEd", "Preview", "Preview"),
            Some(Action::Preview),
            false,
            false,
        );
        bar.divider(true);
        bar.button(
            Some(Icon::Settings),
            FText::localized("LevelEditorToolBar", "QuickSettingsCombo", "Settings"),
            Some(Action::Menu(9)),
            true,
            self.menu == Some(9),
        );
        bar.paint(ui, rect);
    }

    /// Keep project navigation and viewport commands grouped around the mode switcher.
    fn project_tools(&self, ui: &mut Canvas, rect: Rect) {
        let mut bar = slate::SMultiBoxWidget::new(slate::FToolBarStyle::SLIM, ui.transform);
        bar.button(Some(Icon::Save), "", None, false, false);
        bar.button(Some(Icon::Browse), "", Some(Action::Drawer), false, false);
        bar.divider(false);
        bar.styled_button(
            slate::EToolBarBlock::Mode,
            Some(Icon::SelectMode),
            FText::localized(
                "UICommands.EditorViewportCommands",
                "SelectMode",
                "Select Mode",
            ),
            Some(Action::Menu(5)),
            true,
            false,
        );
        bar.divider(false);
        bar.button(
            Some(Icon::PlaceActors),
            "",
            Some(Action::Menu(11)),
            true,
            false,
        );
        bar.button(Some(Icon::Blueprint), "", None, true, false);
        bar.button(
            Some(Icon::Cinematic),
            "",
            Some(Action::Menu(16)),
            true,
            false,
        );
        bar.button(Some(Icon::Panels), "", Some(Action::Menu(12)), true, false);
        bar.styled_button(
            slate::EToolBarBlock::Settings,
            Some(Icon::More),
            "",
            Some(Action::Menu(9)),
            false,
            false,
        );
        bar.divider(false);
        bar.styled_button(
            slate::EToolBarBlock::Start,
            Some(Icon::Play),
            "",
            Some(Action::Preview),
            false,
            self.preview,
        );
        for icon in [Icon::SingleFrameAdvance, Icon::Stop, Icon::PlaySimulate] {
            bar.styled_button(
                slate::EToolBarBlock::Middle,
                Some(icon),
                "",
                None,
                false,
                false,
            );
        }
        bar.styled_button(
            slate::EToolBarBlock::EndSettings,
            Some(Icon::More),
            "",
            Some(Action::Menu(14)),
            false,
            false,
        );
        bar.paint(ui, rect);
    }

    /// Lay out the snapping command group and expose its individual submenus.
    fn snap_menu(&self, ui: &mut Canvas, origin: Rect, menu: usize) {
        use slate_core::layout::{FMargin, SVerticalBox, Slot};
        let ns = "UnrealEdViewportToolbar";
        let widget = &self.camera.widget;
        let snap = [
            (
                FText::localized(ns, "SurfaceSnapLabel", "Surface"),
                Action::SnapSurface,
                widget.surface.enabled,
                Some(20),
            ),
            (
                FText::localized(ns, "LocationSnapLabel", "Location"),
                Action::Snap(0),
                widget.snapping[0],
                Some(17),
            ),
            (
                FText::localized(ns, "RotationSnapLabel", "Rotation"),
                Action::Snap(1),
                widget.snapping[1],
                Some(18),
            ),
            (
                FText::localized(ns, "ScaleSnapLabel", "Scale"),
                Action::Snap(2),
                widget.snapping[2],
                Some(19),
            ),
            (
                FText::localized(ns, "AlignGridToActorLabel", "Align Grid"),
                Action::ToggleGridAlignment,
                self.camera.alignment.enabled,
                Some(13),
            ),
        ];
        let align = [
            (
                FText::localized(ns, "GridAlignmentLabel", "Grid Alignment"),
                Action::ToggleGridAlignment,
                self.camera.alignment.enabled,
                None,
            ),
            (
                FText::localized(
                    "UICommands.EditorViewportCommands",
                    "AlignGridToActor",
                    "Align Grid to Actor",
                ),
                Action::PickGridActor,
                self.camera.alignment.picking,
                None,
            ),
        ];
        let items = if menu == 13 {
            align.as_slice()
        } else {
            snap.as_slice()
        };
        let height = slate::FToolBarStyle::VIEWPORT.row_height();
        let font = FSlateFontInfo::NORMAL;
        let mut slots = Vec::new();
        for &(label, _, _, child) in items {
            let text = ui
                .transform
                .measure(label, font)
                .map_or(label.chars().count() as i32 * 8, |m| m.0);
            slots.push(Slot::auto(
                text + 16 + if child.is_some() { height } else { 0 },
                height,
            ));
        }
        let size = SVerticalBox::compute_desired_size(&slots);
        let x = origin.min.x.min((ui.draw.bounds.max.x - size.x - 8).max(0));
        let y = origin.max.y;
        let menu = Rect::new(x, y, x + size.x + 8, y + size.y + 8);
        ui.hit(ui.draw.bounds, Action::Dismiss);
        ui.draw.rounded(menu, Style::DROPDOWN, 4);
        let rows = SVerticalBox::on_arrange_children(FMargin::symmetric(4, 4).inset(menu), &slots);
        for (mut row, &(label, cmd, checked, child)) in rows.into_iter().zip(items) {
            if let Some(id) = child {
                let mut arrow = row;
                arrow.min.x = arrow.max.x - height;
                row.max.x = arrow.min.x;
                ui.button(arrow, "", Action::Menu(id), false);
                ui.icon(
                    arrow.min.x + height / 2,
                    arrow.min.y + height / 2,
                    Icon::Chevron,
                    FG,
                );
            }
            ui.button(row, label, cmd, checked);
        }
    }

    /// Arrange equal-width grid lists using the configured intervals and measured section labels.
    fn grid_popup(&self, ui: &mut Canvas, origin: Rect, axis: usize) {
        use slate_core::layout::{FMargin, SHorizontalBox, SVerticalBox, Slot};
        let ns = "UnrealEdViewportToolbar";
        let labels = [
            FText::localized(ns, "LocationSnapText", "Snap Sizes"),
            FText::localized(ns, "RotationCommonText", "Rotation Increment"),
            FText::localized(ns, "ScaleSnapSizesSectionLabel", "Snap Sizes"),
            FText::localized(ns, "RotationDivisions360DegreesText", "Divisions of 360°"),
        ];
        let columns: &[usize] = match axis {
            0 => &[0],
            1 => &[1, 3],
            _ => &[2],
        };
        let mut width = 0;
        let mut rows = 0;
        let font = FSlateFontInfo::NORMAL;
        let lists: Vec<Vec<String>> = columns
            .iter()
            .map(|&i| {
                let mut values = vec![labels[i].to_owned()];
                let unit = if axis == 1 { "°" } else { "" };
                values.extend(self.grids.sizes[i].iter().map(|v| format!("{v}{unit}")));
                for value in &values {
                    width = width.max(
                        ui.transform
                            .measure(value, font)
                            .map_or(value.chars().count() as i32 * 8, |m| m.0),
                    );
                }
                rows = rows.max(values.len());
                values
            })
            .collect();
        let height = slate::FToolBarStyle::VIEWPORT.row_height();
        let padding = FMargin::symmetric(4, 4);
        let slots = vec![Slot::auto(width + 32, rows as i32 * height); columns.len()];
        let desired = SHorizontalBox::compute_desired_size(&slots);
        let x = origin
            .min
            .x
            .min((ui.draw.bounds.max.x - desired.x - 8).max(0));
        let y = origin.max.y;
        let bounds = Rect::new(x, y, x + desired.x + 8, y + desired.y + 8);
        ui.hit(ui.draw.bounds, Action::Dismiss);
        ui.draw.rounded(bounds, Style::DROPDOWN, 4);
        let rects = SHorizontalBox::on_arrange_children(padding.inset(bounds), &slots);
        for ((rect, &list), values) in rects.into_iter().zip(columns).zip(lists) {
            let cells =
                SVerticalBox::on_arrange_children(rect, &vec![Slot::auto(0, height); values.len()]);
            ui.label(
                FMargin::symmetric(8, 0).inset(cells[0]),
                &values[0],
                font,
                slate::MUTED,
            );
            for (index, (cell, text)) in cells.into_iter().zip(values).skip(1).enumerate() {
                let checked = self.grids.list(axis) == list && self.grids.indices[axis] == index;
                ui.button(cell, &text, Action::SnapSize(list, index), checked);
            }
        }
    }

    /// Reserve a separate toolbar above the scene so widgets never hide picked geometry.
    fn project_bar(&self, ui: &mut Canvas, rect: Rect) {
        use super::EWidgetMode as Mode;
        let widget = &self.camera.widget;
        let mut bar = slate::SMultiBoxWidget::new(slate::FToolBarStyle::VIEWPORT, ui.transform);
        bar.button(
            Some(Icon::SelectMode),
            "",
            Some(Action::Menu(5)),
            true,
            false,
        );
        for (icon, mode) in [
            (Icon::Arrow, Mode::Select),
            (Icon::Move, Mode::Translate),
            (Icon::Rotate, Mode::Rotate),
            (Icon::Scale, Mode::Scale),
        ] {
            bar.button(
                Some(icon),
                "",
                Some(Action::Widget(mode)),
                false,
                widget.mode == mode,
            );
        }
        bar.divider(false);
        bar.button(
            Some(Icon::CoordinateSystem(widget.local)),
            "",
            Some(Action::LocalAxes),
            false,
            widget.local,
        );
        bar.styled_button(
            slate::EToolBarBlock::Settings,
            Some(Icon::More),
            "",
            Some(Action::Menu(11)),
            false,
            false,
        );
        bar.divider(false);
        bar.button(Some(Icon::Magnet), "", Some(Action::Menu(21)), true, false);
        bar.button(
            Some(Icon::SnapSurface(widget.surface.rotate)),
            "",
            Some(Action::SnapSurface),
            false,
            widget.surface.enabled,
        );
        bar.styled_button(
            slate::EToolBarBlock::Raised,
            None,
            &widget.surface.offset.to_string(),
            Some(Action::Menu(20)),
            true,
            false,
        );
        for (i, icon) in [Icon::SnapLocation, Icon::SnapRotation, Icon::SnapScale]
            .into_iter()
            .enumerate()
        {
            bar.button(
                Some(icon),
                "",
                Some(Action::Snap(i)),
                false,
                widget.snapping[i],
            );
            let suffix = if i == 1 { "°" } else { "" };
            bar.styled_button(
                slate::EToolBarBlock::Raised,
                None,
                &format!("{}{suffix}", widget.increments[i]),
                Some(Action::Menu(17 + i)),
                true,
                false,
            );
        }
        bar.divider(false);
        bar.button(
            Some(Icon::AlignGrid(self.camera.alignment.enabled)),
            "",
            Some(Action::Menu(13)),
            true,
            self.camera.alignment.enabled,
        );
        bar.divider(true);
        bar.button(
            Some(match self.camera.projection {
                ELevelViewportType::Perspective => Icon::ViewCamera,
                ELevelViewportType::Top => Icon::ViewTop,
                ELevelViewportType::Bottom => Icon::ViewBottom,
                ELevelViewportType::Front => Icon::ViewFront,
                ELevelViewportType::Back => Icon::ViewBack,
                ELevelViewportType::Left => Icon::ViewLeft,
                ELevelViewportType::Right => Icon::ViewRight,
            }),
            self.camera.projection.caption(),
            Some(Action::Menu(7)),
            true,
            false,
        );
        let speed = format!("{:.2}", self.camera_speed());
        bar.button(
            Some(Icon::CameraSpeed),
            speed.trim_end_matches('0').trim_end_matches('.'),
            Some(Action::Menu(15)),
            true,
            false,
        );
        bar.button(
            Some(Icon::Light),
            self.camera.mode.caption(),
            Some(Action::Menu(10)),
            true,
            false,
        );
        bar.button(Some(Icon::Eye), "", Some(Action::Menu(8)), true, false);
        bar.button(Some(Icon::Timer), "", Some(Action::Menu(12)), true, false);
        bar.button(
            Some(Icon::Grid),
            "",
            Some(Action::Grid),
            false,
            self.camera.grid,
        );
        bar.button(Some(Icon::Settings), "", Some(Action::Menu(9)), true, false);
        bar.styled_button(
            slate::EToolBarBlock::Settings,
            Some(Icon::More),
            "",
            Some(Action::Menu(11)),
            false,
            false,
        );
        bar.button(Some(Icon::Panels), "", Some(Action::Sidebar), false, false);
        ui.draw.fill(rect, PANEL);
        bar.paint(ui, rect);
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
        let Some(origin) = self.menu_origin.or_else(|| ui.anchor(Action::Menu(n))) else {
            return;
        };
        let left = |width: i32| origin.min.x.min((ui.draw.bounds.width() - width).max(0));
        let top = origin.max.y;
        if n == 21 || n == 13 {
            self.snap_menu(ui, origin, n);
            return;
        }
        if n == 20 {
            let rotate = FText::localized(
                "UICommands.EditorViewportCommands",
                "RotateToSurfaceNormal",
                "Rotate to Surface Normal",
            );
            let offset = FText::localized(
                "UnrealEdViewportToolbar",
                "SurfaceOffsetLabel",
                "Surface Offset",
            );
            let size = |s: &str| {
                ui.transform
                    .measure(s, FSlateFontInfo::NORMAL)
                    .unwrap_or((0, 16, 0))
            };
            let width = (size(rotate).0 + 32).max(size(offset).0 + 100 + 10);
            let height = slate::FToolBarStyle::VIEWPORT.row_height();
            let x = left(width);
            let surface = self.camera.widget.surface;
            ui.hit(ui.draw.bounds, Action::Dismiss);
            ui.draw.rounded(
                Rect::new(x, top, x + width, top + height * 2 + 8),
                Style::DROPDOWN,
                4,
            );
            let y = top + 4;
            ui.button(
                Rect::new(x + 4, y, x + width - 4, y + height),
                rotate,
                Action::RotateToNormal,
                surface.rotate,
            );
            let y = y + height;
            ui.label(
                Rect::new(x + 4, y, x + width - 104, y + height),
                offset,
                FSlateFontInfo::NORMAL,
                FG,
            );
            ui.button(
                Rect::new(x + width - 104, y, x + width - 4, y + height),
                &surface.offset.to_string(),
                Action::SurfaceOffset,
                false,
            );
            return;
        }
        if (17..=19).contains(&n) {
            self.grid_popup(ui, origin, n - 17);
            return;
        }
        if n == 16 {
            let x = left(252);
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
            self.speed_popup(ui, left(208), top);
            return;
        }
        let (x, y) = (left(205), top);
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
