pub use output_log::{FOutputDevice, SOutputLog};
use slate::{FG, Icon, MUTED, PANEL, SCanvas};
use slate_core::FText;
use slate_core::Rect;

#[derive(Default)]
pub struct SStatusBar {
    pub log: SOutputLog,
}

impl SStatusBar {
    /// Keep command input and output controls anchored to the bottom of the main frame.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        actions: [A; 6],
        message: &str,
        summary: &str,
        project: Option<bool>,
    ) {
        let (w, h) = (ui.draw.bounds.width(), ui.draw.bounds.height());
        let [drawer, toggle, focus, clear_input, clear_log, diagnose] = actions;
        let y = h - 34;
        let saved = ui.draw.clip;
        if self.log.open {
            self.log
                .paint(ui, SOutputLog::bounds(w, h), toggle, clear_log, focus);
        }
        use slate_core::font::{FSlateFontInfo, FSlateFontRenderer};
        use slate_core::layout::{FMargin, SHorizontalBox, Slot};
        let normal = FSlateFontInfo::NORMAL;
        let measure = |s: &str| FSlateFontRenderer::measure(s, normal).map_or(0, |m| m.0);
        let slot = |s: &str| {
            let mut item = Slot::auto(16 + 12 + if s.is_empty() { 0 } else { 6 + measure(s) }, 32);
            item.padding = FMargin::symmetric(1, 0);
            item
        };
        let content = FText::localized(
            "StatusBar",
            "StatusBar_ContentBrowserButton",
            "Content Drawer",
        );
        let output = FText::localized("StatusBar", "StatusBar_OutputLogButton", "Output Log");
        let cmd = FText::localized("SOutputLog", "ConsoleCommandExecutorDisplayName", "Cmd");
        let modified = project == Some(true);
        let info = [
            (
                Icon::Diagnostics,
                FText::localized("EditorPerformance", "Diagnostics", "Diagnostics"),
                Some(diagnose),
            ),
            (
                Icon::Terminal,
                FText::localized("InsightsEditor", "Trace", "Trace"),
                Some(toggle),
            ),
            (Icon::Timer, "", None),
            (Icon::Monitor, "", None),
            (
                Icon::Server,
                FText::localized("ZenStatusBar", "ZenStatusBarName", "Zen Server"),
                None,
            ),
            (
                Icon::Save,
                if modified {
                    "Unsaved"
                } else {
                    FText::localized("UnsavedAssetsTracker", "All_Saved", "All Saved")
                },
                None,
            ),
            (
                Icon::Branch,
                FText::localized(
                    "SourceControlCommands",
                    "SourceControlStatus_Error_Off",
                    "Revision Control",
                ),
                None,
            ),
        ];
        let mut input = Slot::auto(0, 26);
        input.padding = FMargin::symmetric(4, 3);
        let command = slate::SBox {
            child: input,
            width_override: Some(300),
            height_override: None,
        };
        let size = command.compute_desired_size();
        let mut slots = vec![
            slot(content),
            slot(output),
            slot(cmd),
            Slot::auto(size.x, size.y),
            Slot::fill(1),
        ];
        let mut show = project.is_some() && message.is_empty();
        if show {
            slots.extend(info.iter().map(|(_, text, _)| slot(text)));
            if SHorizontalBox::compute_desired_size(&slots).x > w - 8 {
                slots.truncate(5);
                show = false;
            }
        }
        if !show && !summary.is_empty() {
            slots.push(Slot::auto(measure(summary) + 12, 32));
        }
        let overflow = SHorizontalBox::compute_desired_size(&slots).x - (w - 8);
        if overflow > 0 {
            slots[3].desired.x = (size.x - overflow).max(0);
        }
        let cells = SHorizontalBox::on_arrange_children(Rect::new(4, y, w - 4, h - 2), &slots);
        for &r in &cells {
            ui.draw.fill(r, PANEL);
        }
        ui.tool(
            cells[0],
            Icon::ContentBrowser,
            content,
            drawer,
            false,
            false,
        );
        ui.tool(cells[1], Icon::Panels, output, toggle, self.log.open, false);
        ui.tool(cells[2], Icon::Terminal, cmd, focus, false, false);
        if cells[3].width() > 32 {
            self.log.input.paint(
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
        }
        if show {
            for ((icon, text, action), &r) in info.into_iter().zip(&cells[5..]) {
                if let Some(action) = action {
                    ui.tool(r, icon, text, action, false, false);
                } else {
                    let tint = if modified && matches!(icon, Icon::Save) {
                        0xf1b752
                    } else {
                        FG
                    };
                    ui.icon(r.min.x + 14, r.min.y + r.height() / 2, icon, tint);
                    if !text.is_empty() {
                        ui.label(
                            Rect::new(r.min.x + 28, r.min.y, r.max.x, r.max.y),
                            text,
                            normal,
                            tint,
                        );
                    }
                }
            }
        } else {
            if cells[4].width() > 12 {
                ui.label(
                    FMargin::symmetric(6, 0).inset(cells[4]),
                    message,
                    normal,
                    MUTED,
                );
            }
            if let Some(&r) = cells.get(5) {
                ui.label(FMargin::symmetric(6, 0).inset(r), summary, normal, FG);
            }
        }
        ui.draw.set_clip(saved);
    }
}
