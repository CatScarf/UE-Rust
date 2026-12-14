#[path = "SMenuBuilder.rs"]
mod builder;
use crate::{Icon, SCanvas};
pub use builder::{FMenuBuilder, FMenuSearch};
use slate_core::layout::{Align, FMargin, SHorizontalBox, SVerticalBox, Slot};
use slate_core::{Rect, font::FSlateFontInfo, style::FStyleColors as Style};

#[derive(Clone, Copy)]
pub enum EUserInterfaceActionType {
    Button,
    DisabledButton,
    ToggleButton(bool),
    DisabledToggle(bool),
    RadioButton(bool),
    Numeric(f32),
    Integer(u32),
    Heading,
    Summary,
}

pub struct SMenuEntryBlock<A> {
    pub label: String,
    pub kind: EUserInterfaceActionType,
    pub command: A,
    pub submenu: Option<A>,
}

impl<A: Copy + PartialEq> SMenuEntryBlock<A> {
    const PADDING: FMargin = FMargin {
        left: 12,
        top: 1,
        right: 5,
        bottom: 1,
    };
    const HEADING: FSlateFontInfo = FSlateFontInfo {
        points: 7,
        ..FSlateFontInfo::NORMAL_BOLD
    };

    /// Reserve a linked check column, a flexible text run and a trailing submenu indicator.
    fn slots(&self, ui: &SCanvas<A>) -> [Slot; 3] {
        let mut mark = Slot::auto(18, 18);
        mark.padding.left = 2;
        mark.padding.right = 8;
        mark.vertical = Align::Center;
        let heading = matches!(self.kind, EUserInterfaceActionType::Heading);
        let (w, h, _) = ui
            .transform
            .measure(
                &self.label,
                if heading {
                    Self::HEADING
                } else {
                    FSlateFontInfo::NORMAL
                },
            )
            .unwrap_or((self.label.chars().count() as i32 * 8, 16, 0));
        if heading || matches!(self.kind, EUserInterfaceActionType::Summary) {
            let mut slot = Slot::auto(w, h);
            slot.padding = if heading {
                FMargin::symmetric(12, 6)
            } else {
                FMargin::symmetric(26, 3)
            };
            return [slot, Slot::auto(0, 0), Slot::auto(0, 0)];
        }
        if matches!(
            self.kind,
            EUserInterfaceActionType::Numeric(_) | EUserInterfaceActionType::Integer(_)
        ) {
            let mut label = Slot::auto(w, h);
            label.padding.left = 2;
            label.padding.right = 3;
            label.vertical = Align::Center;
            let mut input = Slot::auto(80, 18);
            input.padding = FMargin::symmetric(6, 0);
            input.horizontal = Align::End;
            input.stretch = 1;
            return [label, input, Slot::auto(0, 0)];
        }
        let mut text = Slot::auto(w, h);
        text.stretch = 1;
        text.padding.left = 2;
        let mut arrow = Slot::auto(if self.submenu.is_some() { 16 } else { 0 }, 16);
        if self.submenu.is_some() {
            arrow.padding.left = 7;
        }
        arrow.vertical = Align::Center;
        [mark, text, arrow]
    }

    /// Draw a state indicator independently of hover and pointer capture.
    fn indicator(&self, ui: &mut SCanvas<A>, rect: Rect) {
        let center = rect.min.x + rect.width() / 2;
        let mid = rect.min.y + rect.height() / 2;
        match self.kind {
            EUserInterfaceActionType::Button
            | EUserInterfaceActionType::DisabledButton
            | EUserInterfaceActionType::Numeric(_)
            | EUserInterfaceActionType::Integer(_)
            | EUserInterfaceActionType::Heading
            | EUserInterfaceActionType::Summary => {}
            EUserInterfaceActionType::ToggleButton(on)
            | EUserInterfaceActionType::DisabledToggle(on) => {
                ui.draw.rounded(rect, Style::HOVER, 3);
                ui.draw
                    .rounded(FMargin::symmetric(1, 1).inset(rect), Style::PANEL, 2);
                if on {
                    ui.icon(center, mid, Icon::Check, 0xffffff);
                }
            }
            EUserInterfaceActionType::RadioButton(on) => {
                let mut circle = Slot::auto(8, 8);
                circle.horizontal = Align::Center;
                circle.vertical = Align::Center;
                ui.draw.rounded(
                    circle.arrange(rect),
                    if on { 0xffffff } else { Style::INPUT },
                    4,
                );
            }
        }
    }

    /// Give the submenu arrow a separate hit target from its toggle.
    pub fn paint(&self, ui: &mut SCanvas<A>, row: Rect) {
        use EUserInterfaceActionType as Kind;
        if matches!(self.kind, Kind::Summary | Kind::Heading) {
            let heading = matches!(self.kind, Kind::Heading);
            let slot = self.slots(ui)[0];
            ui.label(
                slot.padding.inset(row),
                &self.label,
                if heading {
                    Self::HEADING
                } else {
                    FSlateFontInfo::NORMAL
                },
                if heading {
                    crate::MUTED
                } else {
                    Style::FOREGROUND
                },
            );
            return;
        }
        let number = match self.kind {
            Kind::Numeric(value) => Some(format!("{value:.1}")),
            Kind::Integer(value) => Some(value.to_string()),
            _ => None,
        };
        if let Some(number) = number {
            let cells =
                SHorizontalBox::on_arrange_children(Self::PADDING.inset(row), &self.slots(ui));
            ui.label(
                cells[0],
                &self.label,
                FSlateFontInfo::NORMAL,
                Style::FOREGROUND,
            );
            let input = FMargin {
                left: 2,
                right: 3,
                ..FMargin::default()
            }
            .inset(cells[1]);
            ui.draw.rounded(input, Style::INPUT, 3);
            ui.button(input, &number, self.command, false);
            return;
        }
        let disabled = matches!(self.kind, Kind::DisabledToggle(_) | Kind::DisabledButton);
        let open = self.submenu.is_some()
            && self.submenu == ui.menu_child
            && !ui.draw.clip.contains(ui.pointer);
        let hover = !disabled
            && (open
                || ui
                    .menu_focus
                    .map_or_else(|| row.contains(ui.pointer), |focus| self.command == focus));
        if hover {
            ui.draw.fill(row, Style::PRIMARY);
        }
        let cells = SHorizontalBox::on_arrange_children(Self::PADDING.inset(row), &self.slots(ui));
        self.indicator(ui, cells[0]);
        let color = if disabled {
            Style::disabled(Style::FOREGROUND, Style::DROPDOWN)
        } else if hover {
            0xffffff
        } else {
            Style::FOREGROUND
        };
        ui.label(cells[1], &self.label, FSlateFontInfo::NORMAL, color);
        if disabled {
            return;
        }
        let mut action = row;
        if let Some(child) = self.submenu {
            let arrow = cells[2];
            if child != self.command {
                action.max.x = arrow.min.x;
            }
            ui.icon(
                arrow.min.x + arrow.width() / 2,
                arrow.min.y + arrow.height() / 2,
                Icon::SubMenuIndicator,
                color,
            );
            if child != self.command {
                ui.hit(
                    Rect::new(action.max.x, row.min.y, row.max.x, row.max.y),
                    child,
                );
            }
        }
        ui.hit(action, self.command);
    }

    /// Measure each list, then arrange equal-width columns above or below the anchor.
    pub fn popup(
        ui: &mut SCanvas<A>,
        origin: crate::SMenuAnchor,
        dismiss: A,
        columns: &[(&str, Vec<Self>)],
    ) {
        Self::popup_with_toolbars(ui, origin, dismiss, columns, &[]);
    }

    /// Measure embedded toolbars before choosing a popup placement.
    pub fn popup_with_toolbars(
        ui: &mut SCanvas<A>,
        origin: crate::SMenuAnchor,
        dismiss: A,
        columns: &[(&str, Vec<Self>)],
        bars: &[(&str, crate::SMultiBoxWidget<A>)],
    ) {
        let mut width = 0;
        let mut height = 0;
        let mut layouts = Vec::new();
        let heading = FMargin::symmetric(12, 6);
        for (title, entries) in columns {
            let mut rows = Vec::new();
            if !title.is_empty() {
                let (w, h, _) = ui.transform.measure(title, Self::HEADING).unwrap_or((
                    title.chars().count() as i32 * 6,
                    12,
                    0,
                ));
                let mut header = Slot::auto(w, h);
                header.padding = heading;
                rows.push(header);
            }
            for entry in entries {
                let size = SHorizontalBox::compute_desired_size(&entry.slots(ui));
                let pad = if matches!(
                    entry.kind,
                    EUserInterfaceActionType::Summary | EUserInterfaceActionType::Heading
                ) {
                    FMargin::default()
                } else {
                    Self::PADDING
                };
                rows.push(Slot::auto(
                    size.x + pad.left + pad.right,
                    size.y + pad.top + pad.bottom,
                ));
            }
            let size = SVerticalBox::compute_desired_size(&rows);
            width = width.max(size.x);
            height = height.max(size.y);
            layouts.push(rows);
        }
        let mut tools = Vec::new();
        for (title, bar) in bars {
            let (w, h, _) = ui.transform.measure(title, Self::HEADING).unwrap_or((
                title.chars().count() as i32 * 6,
                12,
                0,
            ));
            let mut header = Slot::auto(w, h);
            header.padding = heading;
            let extent = bar.compute_desired_size();
            tools.extend([header, Slot::auto(extent.x, extent.y)]);
        }
        let extent = SVerticalBox::compute_desired_size(&tools);
        let size = (width * columns.len() as i32).max(extent.x) + 8;
        height += extent.y;
        let panel = origin.arrange(ui.draw.bounds, size, height + 8);
        if origin.placement == crate::EMenuPlacement::MenuRight {
            ui.hit(panel, dismiss);
        } else {
            ui.hit(ui.draw.bounds, dismiss);
        }
        let saved = ui.draw.clip;
        ui.draw.set_clip(panel);
        ui.draw.rounded(panel, Style::DROPDOWN, 4);
        let mut inner = FMargin::symmetric(4, 4).inset(panel);
        let slots = SVerticalBox::on_arrange_children(inner, &tools);
        for ((title, bar), row) in bars.iter().zip(slots.as_chunks::<2>().0) {
            ui.label(row[0], title, Self::HEADING, crate::MUTED);
            bar.paint(ui, row[1]);
        }
        inner.min.y += extent.y;
        let rects = SHorizontalBox::on_arrange_children(inner, &vec![Slot::fill(1); columns.len()]);
        for ((rect, layout), (title, entries)) in rects.into_iter().zip(layouts).zip(columns) {
            let mut rows = SVerticalBox::on_arrange_children(rect, &layout).into_iter();
            if !title.is_empty()
                && let Some(header) = rows.next()
            {
                ui.label(header, title, Self::HEADING, crate::MUTED);
            }
            for (cell, entry) in rows.zip(entries) {
                let start = ui.hits.len();
                entry.paint(ui, cell);
                ui.menu_row(start, entry.submenu);
            }
        }
        ui.draw.set_clip(saved);
    }
}
