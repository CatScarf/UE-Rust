pub use output_log::FLogCommands;
pub use output_log::{ELogAction, ELogMenu, ELogStyle, FOutputDevice, SOutputLog};
use slate::{FG, Icon, MUTED, PANEL, SCanvas};
use slate_core::FText;
use slate_core::Rect;
pub use tool_widgets::{SDrawerOverlay, SWidgetDrawer};

#[derive(Default)]
pub struct SStatusBar {
    pub log: SOutputLog,
    pub content_open: bool,
    pub content_drawer: SWidgetDrawer,
    pub log_drawer: SWidgetDrawer,
    pub compiler_available: bool,
    pub live_link_hub: bool,
    pub zen_ready: bool,
}

impl SStatusBar {
    pub const HEIGHT: i32 = slate::FToolBarStyle::STATUS_BAR.row_height();

    /// Anchor the panel strip inside the window frame.
    pub fn bounds(mut bounds: Rect) -> Rect {
        bounds.min.y = (bounds.max.y - Self::HEIGHT).max(bounds.min.y);
        bounds
    }

    /// Reserve the status strip while clipping a sliding drawer.
    pub fn content_area(window: Rect, maximized: bool) -> Rect {
        let mut area = window;
        area.max.y = Self::bounds(slate_core::SWindow::client_area(window, maximized))
            .min
            .y;
        area
    }

    /// Arrange the current overlay without shrinking the editor viewport.
    pub fn overlay(&self, window: Rect, maximized: bool) -> Option<SDrawerOverlay> {
        let bar = Self::bounds(slate_core::SWindow::client_area(window, maximized));
        let drawer = if self.content_open {
            &self.content_drawer
        } else if self.log.open {
            &self.log_drawer
        } else {
            return None;
        };
        Some(drawer.arrange(window, bar))
    }

    /// Route resize gestures only to the active drawer.
    pub fn active_drawer(&mut self) -> Option<&mut SWidgetDrawer> {
        if self.content_open {
            Some(&mut self.content_drawer)
        } else if self.log.open {
            Some(&mut self.log_drawer)
        } else {
            None
        }
    }

    /// Keep command input and output controls anchored to the bottom of the main frame.
    pub fn paint<A: Copy + PartialEq>(
        &self,
        ui: &mut SCanvas<A>,
        actions: [A; 6],
        log_commands: FLogCommands<A>,
        (message, summary): (&str, &str),
        project: Option<usize>,
        maximized: bool,
    ) {
        let [drawer, toggle, focus, clear_input, diagnose, resize] = actions;
        let bounds = Self::bounds(slate_core::SWindow::client_area(ui.draw.bounds, maximized));
        let saved = ui.draw.clip;
        if self.log.open
            && !self.content_open
            && let Some(overlay) = self.overlay(ui.draw.bounds, maximized)
        {
            overlay.paint(ui, resize, self.log_drawer.resizing());
            self.log.paint(ui, overlay.content, log_commands, true);
        }
        use slate_core::font::FSlateFontInfo;
        use slate_core::layout::{FMargin, SHorizontalBox, Slot};
        let normal = FSlateFontInfo::NORMAL;
        let measure = |s: &str| ui.transform.measure(s, normal).map_or(0, |m| m.0);
        let content = FText::localized(
            "StatusBar",
            "StatusBar_ContentBrowserButton",
            "Content Drawer",
        );
        let output = FText::localized("StatusBar", "StatusBar_OutputLogButton", "Output Log");
        let cmd = FText::localized("SOutputLog", "ConsoleCommandExecutorDisplayName", "Cmd");
        let count = project.unwrap_or_default();
        let saved_text = if count == 0 {
            FText::localized("UnsavedAssetsTracker", "All_Saved", "All Saved").to_owned()
        } else {
            FText::localized("UnsavedAssetsTracker", "Unsaved Assets", "{0} Unsaved")
                .replace("{0}", &count.to_string())
        };
        let padded = |width| {
            let mut item = Slot::auto(width, 16);
            item.padding = FMargin::symmetric(2, 2);
            item.vertical = slate_core::layout::Align::Center;
            item
        };
        let drawer_rows = [
            (Icon::ContentBrowser, content, drawer, self.content_open),
            (Icon::OutputLog, output, toggle, self.log.open),
            (Icon::Terminal, cmd, focus, false),
        ]
        .map(|(icon, title, action, active)| {
            let mut row = vec![padded(16), padded(measure(title))];
            let mut margin = FMargin::symmetric(2 + 4 + 2, 0);
            if matches!(icon, Icon::Terminal) {
                row.push(padded(16));
                margin.left = 2 + 6 + 4;
                margin.right = 4 + 4;
            }
            (icon, title, action, active, row, margin)
        });
        let info = [
            (
                Icon::Diagnostics,
                FText::localized("EditorPerformance", "Diagnostics", "Diagnostics"),
                false,
                3,
            ),
            (
                Icon::TraceStatus,
                FText::localized("InsightsEditor", "Trace", "Trace"),
                true,
                3,
            ),
            (
                Icon::ZenBackground(self.zen_ready),
                FText::localized("ZenStatusBar", "ZenStatusBarName", "Zen Server"),
                true,
                3,
            ),
            (Icon::AssetStatus(count > 0), saved_text.as_str(), false, 5),
            (
                Icon::Branch,
                FText::localized(
                    "SourceControlCommands",
                    "SourceControlStatus_Error_Off",
                    "Revision Control",
                ),
                true,
                5,
            ),
        ];
        let trace_height = ui
            .transform
            .line_height(normal)
            .map_or(16., |height| (height + 2.).max(16.));
        let blocks = info.map(|(icon, label, menu, gap)| {
            let mut text = Slot::auto(measure(label), 16);
            text.padding.left = gap;
            if matches!(icon, Icon::ZenBackground(_)) {
                text.padding.right = 10;
            }
            let mut row = vec![Slot::auto(16, 16), text];
            if menu {
                row.push(padded(16));
            }
            for slot in &mut row {
                slot.vertical = slate_core::layout::Align::Center;
            }
            if matches!(icon, Icon::TraceStatus) {
                let mut record = Slot::auto(16, 16);
                record.vertical = slate_core::layout::Align::End;
                record.padding = FMargin::symmetric(2, 1);
                record.padding.bottom += 3;
                record.padding.left = 6 + 4 + 2;
                record.padding.right = 2;
                let mut snapshot = record;
                // The recording label reserves its leading padding even when the label is empty.
                record.padding.right += 4;
                record.desired.y = trace_height.ceil() as i32;
                snapshot.padding.left = 2 + 4;
                row.extend([record, snapshot]);
            }
            let button = match icon {
                Icon::TraceStatus => FMargin {
                    left: 6 + 4,
                    right: 0,
                    ..Default::default()
                },
                Icon::Diagnostics => FMargin::symmetric(4 + 8, 0),
                _ if menu => FMargin::symmetric(6 + 4, 0),
                _ => FMargin::symmetric(6 + 2, 0),
            };
            (row, button)
        });
        let mut input = Slot::auto(0, slate::SSearchBox::desired_height(ui.transform, false));
        let executor_height = SHorizontalBox::compute_desired_size(&drawer_rows[2].4).y + 2;
        input.desired.y = input.desired.y.max(executor_height);
        input.vertical = slate_core::layout::Align::Center;
        let command = slate::SBox {
            child: input,
            width_override: Some(
                ui.transform
                    .measure(self.log.input.text(), FSlateFontInfo::LOG)
                    .map_or(300, |m| m.0.clamp(300, 600)),
            ),
            height_override: None,
        };
        let size = command.compute_desired_size();
        let mut slots = Vec::new();
        for (_, _, _, _, row, padding) in &drawer_rows {
            let mut cell = Slot::auto(
                SHorizontalBox::compute_desired_size(row).x + padding.left + padding.right,
                Self::HEIGHT,
            );
            cell.padding = FMargin::symmetric(1, 0);
            slots.push(cell);
        }
        slots[2].padding.right = 0;
        let mut console = Slot::auto(size.x, size.y);
        console.padding.right = 2 + 6 + 1;
        slots.push(console);
        let mut status = Slot::fill_content(measure(message) + 2 * (6 + 5), Self::HEIGHT, 1., 1.);
        status.padding = FMargin::symmetric(1, 0);
        slots.push(status);

        let style = slate::FToolBarStyle::STATUS_BAR;
        let mut tools = Vec::new();
        let mut widgets = Vec::new();
        let mut dividers = Vec::new();
        let mut sections = Vec::new();
        if project.is_some() {
            let mut strip = Slot::fill_content(0, Self::HEIGHT, 0., 0.01);
            strip.padding = FMargin::symmetric(1, 0);
            for group in [0..1, 1..2, 2..3, 3..5] {
                for index in group {
                    if (matches!(info[index].0, Icon::AssetStatus(_)) && self.compiler_available)
                        || (matches!(info[index].0, Icon::ZenBackground(_)) && self.live_link_hub)
                    {
                        // Collapsed LiveLinkHub and Compile entries leave their section separators.
                        dividers.push(tools.len());
                        tools.push(style.section_separator());
                    }
                    if !tools.is_empty() {
                        dividers.push(tools.len());
                        tools.push(style.section_separator());
                    }
                    let (row, button) = &blocks[index];
                    widgets.push(tools.len());
                    tools.push(Slot::auto(
                        SHorizontalBox::compute_desired_size(row).x + button.left + button.right,
                        style.icon,
                    ));
                }
                let width = SHorizontalBox::compute_desired_size(&tools).x
                    + style.background.left
                    + style.background.right;
                sections.push((width, tools.len(), widgets.len(), dividers.len()));
                strip.desired.x = width;
            }
            if !tools.is_empty() {
                slots.push(strip);
            }
        } else if !summary.is_empty() {
            slots.push(Slot::auto(measure(summary) + 12, Self::HEIGHT));
        }
        let fixed = SHorizontalBox::compute_desired_size(&slots).x
            - status.desired.x
            - if project.is_some() {
                slots.get(5).map_or(0, |s| s.desired.x)
            } else {
                0
            };
        let overflow = (fixed - bounds.width()).max(0);
        slots[3].desired.x = (size.x - overflow).max(0);
        let mut fractions = vec![0.; slots.len()];
        for (index, (_, title, _, _, row, _)) in drawer_rows.iter().enumerate() {
            let width = row[1].desired.x as f32;
            fractions[index] = ui.transform.text_width(title, normal).unwrap_or(width) - width;
        }
        let mut widths = vec![0.; tools.len()];
        for (id, &index) in widgets.iter().enumerate() {
            let rounded = blocks[id].0[1].desired.x as f32;
            widths[index] = ui
                .transform
                .text_width(info[id].1, normal)
                .unwrap_or(rounded)
                - rounded;
        }
        if let Some(strip) = slots.get(5).filter(|_| project.is_some()) {
            let desired = SHorizontalBox::desired_width(&tools, &widths);
            fractions[5] = desired + (style.background.left + style.background.right) as f32
                - strip.desired.x as f32;
        }
        let arranged = SHorizontalBox::arrange_horizontal(bounds, &slots, &fractions);
        let cells = arranged.iter().map(|s| s.rect).collect::<Vec<_>>();
        let offsets = [0, 1, 2].map(|i| [arranged[i].leading, arranged[i].trailing]);
        let cursor = arranged[3].leading;
        for (&r, [leading, trailing]) in cells.iter().zip(offsets).take(2) {
            let first = ui.draw.elements.len();
            ui.draw.fill(r, PANEL);
            ui.draw.arrange_elements(
                first,
                slate_core::layout::FArrangedSlot {
                    rect: r,
                    leading,
                    trailing,
                },
            );
        }
        let console_start = ui.draw.elements.len();
        ui.draw.fill(
            Rect::new(
                cells[2].min.x,
                bounds.min.y,
                cells[3].max.x + 2 + 6,
                bounds.max.y,
            ),
            PANEL,
        );
        ui.draw.arrange_elements(
            console_start,
            slate_core::layout::FArrangedSlot {
                rect: cells[2],
                leading: offsets[2][0],
                trailing: cursor,
            },
        );
        let message_start = ui.draw.elements.len();
        ui.draw.fill(cells[4], PANEL);
        ui.draw.arrange_elements(message_start, arranged[4]);
        for (((icon, title, action, active, row, padding), &r), [left, right]) in
            drawer_rows.into_iter().zip(&cells).zip(offsets)
        {
            let mut clip = r;
            clip.clip(saved);
            ui.draw.set_clip(clip);
            ui.hit(clip, action);
            let hover = clip.contains(ui.pointer);
            if hover {
                ui.draw
                    .rounded(r, slate_core::style::FStyleColors::HOVER, 4);
            }
            let color = if hover || active { 0xffffff } else { FG };
            let children = SHorizontalBox::on_arrange_children(padding.inset(r), &row);
            let image_tint = ui.icon_highlight(children[0], icon, color);
            let mut image = |slot: Rect, brush, color, offset| {
                let first = ui.draw.elements.len();
                ui.icon(
                    slot.min.x + slot.width() / 2,
                    slot.min.y + slot.height() / 2,
                    brush,
                    color,
                );
                ui.draw.position_elements(first, [offset, 0.]);
            };
            image(children[0], icon, image_tint, left);
            if let Some(&arrow) = children.get(2) {
                image(arrow, Icon::ComboArrow, color, right);
            }
            let first = ui.draw.elements.len();
            ui.label(children[1], title, normal, color);
            ui.draw.position_elements(first, [left, 0.]);
            ui.draw.set_clip(saved);
        }
        if cells[3].width() > 32 {
            let inactive = slate::SSearchBox::default();
            let input = if self.log.open {
                &inactive
            } else {
                &self.log.input
            };
            let first = ui.draw.elements.len();
            input.paint_console(
                ui,
                command.on_arrange_children(cells[3]),
                FText::localized(
                    "SOutputLog",
                    "ConsoleCommandExecutorHintText",
                    "Enter Console Command",
                ),
                focus,
                clear_input,
            );
            ui.draw
                .position_elements(first, [cursor, command.child.vertical_remainder(cells[3])]);
        }
        if cells[4].width() > 2 * (6 + 5) {
            ui.label(
                FMargin::symmetric(6 + 5, 0).inset(cells[4]),
                message,
                normal,
                MUTED,
            );
        }
        if project.is_some() {
            let Some(&strip) = cells.get(5) else {
                ui.draw.set_clip(saved);
                return;
            };
            let (_, tool_count, widget_count, divider_count) = sections
                .into_iter()
                .rev()
                .find(|s| {
                    SHorizontalBox::desired_width(&tools[..s.1], &widths)
                        + (style.background.left + style.background.right) as f32
                        <= strip.width() as f32 + arranged[5].trailing - arranged[5].leading
                            + f32::EPSILON * strip.width() as f32
                })
                .unwrap_or_default();
            tools.truncate(tool_count);
            widgets.truncate(widget_count);
            dividers.truncate(divider_count);
            let area = style.background.inset(strip);
            let first = ui.draw.elements.len();
            ui.draw.fill(strip, PANEL);
            ui.draw.arrange_elements(first, arranged[5]);
            let children = SHorizontalBox::arrange_horizontal(area, &tools, &widths);
            let parent = arranged[5].leading;
            for index in dividers {
                // Negative separator padding extends through the toolbar background.
                let line = children[index].rect;
                let start = ui.draw.elements.len();
                ui.draw
                    .fill(line, slate_core::style::FStyleColors::RECESSED);
                ui.draw
                    .position_elements(start, [parent + children[index].leading, 0.]);
            }
            for (((icon, text, menu, _), (slots, button)), index) in
                info.into_iter().zip(blocks).zip(widgets)
            {
                let r = children[index].rect;
                let row = SHorizontalBox::arrange_horizontal(
                    button.inset(r),
                    &slots,
                    &[0., widths[index]],
                );
                let rects = row.iter().map(|s| s.rect).collect::<Vec<_>>();
                let tint = FG;
                if matches!(icon, Icon::Diagnostics) {
                    ui.hit(r, diagnose);
                    if r.contains(ui.pointer) {
                        ui.draw
                            .rounded(r, slate_core::style::FStyleColors::HOVER, 4);
                    }
                }
                let image_tint = ui.icon_highlight(rects[0], icon, tint);
                if matches!(icon, Icon::TraceStatus) {
                    ui.icon_highlight(rects[3], Icon::TraceCenter, FG);
                    ui.icon_highlight(rects[4], Icon::TraceSnapshot, FG);
                }
                let leading = parent + children[index].leading;
                let mut image = |index: usize, brush, color| {
                    let start = ui.draw.elements.len();
                    let cell = rects[index];
                    ui.icon(
                        cell.min.x + cell.width() / 2,
                        cell.min.y + cell.height() / 2,
                        brush,
                        color,
                    );
                    if matches!(brush, Icon::TraceCenter | Icon::TraceOutline) {
                        ui.draw.fit_brush(
                            start,
                            cell,
                            if matches!(brush, Icon::TraceOutline) {
                                0.5
                            } else {
                                1.
                            },
                        );
                        ui.draw.arrange_vertical(
                            start,
                            cell.height() as f32 - trace_height.min(cell.height() as f32),
                            0.,
                        );
                    }
                    ui.draw.position_elements(
                        start,
                        [
                            leading + row[index].leading,
                            slots[index].vertical_remainder(button.inset(r)),
                        ],
                    );
                };
                image(0, icon, image_tint);
                if menu {
                    image(2, Icon::ComboArrow, tint);
                }
                match icon {
                    Icon::TraceStatus => {
                        image(3, Icon::TraceCenter, 0xffffff);
                        image(3, Icon::TraceOutline, 0xffffff);
                        image(4, Icon::TraceSnapshot, 0xffffff);
                    }
                    Icon::ZenBackground(true) => image(0, Icon::ZenIdle, tint),
                    Icon::ZenBackground(false) => image(0, Icon::ZenUnavailable, FG),
                    _ => {}
                }
                let start = ui.draw.elements.len();
                ui.label(rects[1], text, normal, tint);
                ui.draw
                    .position_elements(start, [leading + row[1].leading, 0.]);
            }
        } else if let Some(&r) = cells.get(5) {
            ui.draw.fill(r, PANEL);
            ui.label(FMargin::symmetric(6, 0).inset(r), summary, normal, FG);
        }
        ui.draw.set_clip(saved);
    }
}
