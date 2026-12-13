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
        let button = |ui: &mut SCanvas<A>, x, right, icon, title: &str, action, active| {
            let r = Rect::new(x, y, right, y + 32);
            ui.draw.fill(r, PANEL);
            ui.tool(r, icon, title, action, active, false);
        };
        button(
            ui,
            4,
            130,
            Icon::Folder,
            FText::localized(
                "StatusBar",
                "StatusBar_ContentBrowserButton",
                "Content Drawer",
            ),
            drawer,
            false,
        );
        if w >= 248 {
            button(
                ui,
                132,
                240,
                Icon::Panels,
                FText::localized("StatusBar", "StatusBar_OutputLogButton", "Output Log"),
                toggle,
                self.log.open,
            );
        }
        if w >= 460 {
            let end = if project.is_some() && w >= 1110 {
                (w - 660).clamp(446, 620)
            } else {
                (w - 165).clamp(446, 655)
            };
            ui.draw.fill(Rect::new(242, y, end, y + 32), PANEL);
            ui.tool(
                Rect::new(244, y, 309, y + 32),
                Icon::Terminal,
                FText::localized("SOutputLog", "ConsoleCommandExecutorDisplayName", "Cmd"),
                focus,
                false,
                false,
            );
            self.log.input.paint(
                ui,
                Rect::new(310, y + 3, end - 5, y + 29),
                FText::localized(
                    "SOutputLog",
                    "ConsoleCommandExecutorHintText",
                    "Enter Console Command",
                ),
                focus,
                clear_input,
            );
            if let Some(modified) = project
                && w >= 1110
                && message.is_empty()
            {
                let x = w - 615;
                ui.draw.fill(Rect::new(end + 2, y, x - 2, y + 32), PANEL);
                button(
                    ui,
                    x,
                    x + 80,
                    Icon::Monitor,
                    FText::localized("EditorPerformance", "Diagnostics", "Diagnostics"),
                    diagnose,
                    false,
                );
                button(
                    ui,
                    x + 82,
                    x + 165,
                    Icon::Terminal,
                    FText::localized("InsightsEditor", "Trace", "Trace"),
                    toggle,
                    self.log.open,
                );
                for (a, b, icon, text) in [
                    (167, 189, Icon::Timer, ""),
                    (191, 218, Icon::Monitor, ""),
                    (
                        220,
                        362,
                        Icon::Server,
                        FText::localized("ZenStatusBar", "ZenStatusBarName", "Zen Server"),
                    ),
                    (
                        364,
                        485,
                        Icon::Save,
                        if modified {
                            "Unsaved"
                        } else {
                            FText::localized("UnsavedAssetsTracker", "All_Saved", "All Saved")
                        },
                    ),
                    (
                        487,
                        612,
                        Icon::Branch,
                        FText::localized(
                            "SourceControlCommands",
                            "SourceControlStatus_Error_Off",
                            "Revision Control",
                        ),
                    ),
                ] {
                    let r = Rect::new(x + a, y, x + b, y + 32);
                    ui.draw.set_clip(r);
                    ui.draw.fill(r, PANEL);
                    let tint = if modified && a == 364 { 0xf1b752 } else { FG };
                    ui.icon(x + a + 12, y + 16, icon, tint);
                    ui.draw.text(x + a + 26, y + 21, text, 13, tint);
                }
                ui.draw.set_clip(saved);
                return;
            }
            let left = (w - 244).max(end + 2);
            if left > end + 5 {
                let r = Rect::new(end + 2, y, left - 2, y + 32);
                ui.draw.fill(r, PANEL);
                ui.draw.set_clip(r);
                ui.draw.text(end + 10, y + 21, message, 13, MUTED);
            }
            let r = Rect::new(left, y, w - 4, y + 32);
            ui.draw.set_clip(r);
            ui.draw.fill(r, PANEL);
            ui.draw.text(left + 10, y + 21, summary, 13, FG);
        }
        ui.draw.set_clip(saved);
    }
}
