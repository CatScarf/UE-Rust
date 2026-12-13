use slate_core::font::FSlateFontInfo as Font;
use slate_core::layout::{FMargin, SHorizontalBox, SVerticalBox, Slot};
use slate_core::{FText, Rect};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct SHomeScreen {
    pub active: bool,
    pub request: Option<PathBuf>,
    pub error: Option<String>,
    projects: Vec<PathBuf>,
    offset: usize,
}

impl SHomeScreen {
    /// Combine the open project with existing local descriptors from the editor history.
    pub fn load(&mut self, current: &Path, layers: &[ue_core::config::FConfigFile]) {
        self.projects.clear();
        self.projects.push(current.to_owned());
        self.offset = 0;
        let mut entries = Vec::new();
        for layer in layers {
            layer.apply_array(
                "/Script/UnrealEd.EditorSettings",
                "RecentlyOpenedProjectFiles",
                &mut entries,
            );
        }
        for entry in entries {
            let Some((_, tail)) = entry.split_once("ProjectName=\"") else {
                continue;
            };
            let Some((name, _)) = tail.split_once('"') else {
                continue;
            };
            let path = PathBuf::from(name.replace("\\\\", "\\"));
            if path.is_absolute()
                && !name.starts_with(['/', '\\'])
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("uproject"))
                && !self.projects.iter().any(|p| {
                    p.to_string_lossy()
                        .replace('\\', "/")
                        .eq_ignore_ascii_case(&path.to_string_lossy().replace('\\', "/"))
                })
                && path.is_file()
            {
                self.projects.push(path);
            }
        }
    }

    /// Resolve a recent project at activation time.
    pub fn project(&self, index: usize) -> Option<&Path> {
        self.projects.get(index).map(PathBuf::as_path)
    }

    /// Move the first visible row without scrolling the hidden level.
    pub fn scroll(&mut self, steps: f32) {
        self.offset = self
            .offset
            .saturating_add_signed(-steps.signum() as isize)
            .min(self.projects.len().saturating_sub(1));
    }

    /// Arrange the home panel using the recent-project section of the main frame.
    pub fn paint<A: Copy>(&self, ui: &mut slate::SCanvas<A>, bounds: Rect, open: fn(usize) -> A) {
        let previous = ui.draw.clip;
        ui.draw.set_clip(bounds);
        ui.draw.fill(bounds, 0x101014);
        let mut logo = Slot::auto(99, 120);
        logo.padding = FMargin::symmetric(0, 32);
        let title = FText::localized("SHomeScreen", "ProjectHomeHome", "Home");
        let font = Font {
            points: 12,
            ..Font::NORMAL
        };
        let width = ui.transform.measure(title, font).map_or(0, |m| m.0) + 48;
        let mut nav = Slot::auto(width, 28);
        nav.padding = FMargin::symmetric(8, 0);
        let desired = SVerticalBox::compute_desired_size(&[logo, nav]);
        let columns = SHorizontalBox::on_arrange_children(
            bounds,
            &[Slot::auto(desired.x + 16, 0), Slot::fill(1)],
        );
        ui.draw.fill(columns[0], slate::PANEL);
        let sidebar = SVerticalBox::on_arrange_children(
            FMargin::symmetric(8, 8).inset(columns[0]),
            &[logo, nav],
        );
        if std::env::var_os("UE_ENGINE_DIR").is_some_and(|root| !root.is_empty())
            && let Some(brush) = slate_core::app_style::FAppStyle::brush("HomeScreen.UnrealLogo")
        {
            let mut image = Slot::auto(99, 120);
            image.horizontal = slate_core::layout::Align::Center;
            let rect = SVerticalBox::on_arrange_children(sidebar[0], &[image])[0];
            ui.draw.elements.push((
                bounds,
                slate_core::FSlateDrawElement::Brush(rect, brush, 0xffffff),
            ));
        }
        ui.draw.rounded(sidebar[1], slate::HEADER, 4);
        ui.label(
            FMargin::symmetric(8, 0).inset(sidebar[1]),
            title,
            font,
            slate::FG,
        );
        let content = SHorizontalBox::on_arrange_children(
            columns[1],
            &[Slot::fill(1), Slot::fill(6), Slot::fill(1)],
        )[1];
        let heading = FText::localized("SHomeScreen", "RecentProjects", "Recent Projects");
        let bold = Font {
            points: 18,
            ..Font::NORMAL_BOLD
        };
        let mut header = Slot::auto(0, ui.transform.measure(heading, bold).map_or(28, |m| m.1));
        header.padding.top = 64;
        header.padding.bottom = 48;
        let sections = SVerticalBox::on_arrange_children(content, &[header, Slot::fill(1)]);
        ui.label(sections[0], heading, bold, 0xffffff);
        let area = sections[1];
        let line = ui.transform.measure(heading, font).map_or(20, |m| m.1);
        let count = (area.height() / (line * 2 + 24).max(1)).max(1) as usize;
        let start = self.offset.min(self.projects.len().saturating_sub(count));
        let visible = self.projects.len().saturating_sub(start).min(count);
        let rows =
            SVerticalBox::on_arrange_children(area, &vec![Slot::auto(0, line * 2 + 24); visible]);
        for (index, row) in (start..).zip(rows) {
            let path = &self.projects[index];
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let mut card = FMargin::symmetric(0, 4).inset(row);
            card.clip(bounds);
            ui.hit(card, open(index));
            ui.draw.rounded(
                card,
                if card.contains(ui.pointer) {
                    slate::HEADER
                } else {
                    slate::PANEL
                },
                16,
            );
            let text = SVerticalBox::on_arrange_children(
                FMargin::symmetric(16, 8).inset(card),
                &[Slot::fill(1), Slot::fill(1)],
            );
            ui.label(
                text[0],
                &name,
                Font {
                    points: 12,
                    ..Font::NORMAL_BOLD
                },
                0xffffff,
            );
            ui.label(text[1], &path.to_string_lossy(), Font::NORMAL, slate::FG);
        }
        if let Some(error) = &self.error {
            let mut message = area;
            message.max.y = area.min.y;
            message.min.y = message.max.y - line;
            ui.label(
                message,
                error,
                Font::NORMAL,
                slate_core::style::FStyleColors::WARNING,
            );
        }
        ui.draw.set_clip(previous);
    }
}
