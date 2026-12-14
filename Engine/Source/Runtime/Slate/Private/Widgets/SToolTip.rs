use crate::{FSlateTextBlockLayout, FToolBarStyle, Icon, SCanvas};
use slate_core::{
    Color, Rect, font::FSlateFontInfo as Font, layout::FMargin, style::FStyleColors as Style,
};

#[derive(Clone, Copy)]
pub struct SToolTip<A> {
    pub icon: Icon,
    pub owner: Option<A>,
    pub anchor: Rect,
    tint: Color,
    hit_count: usize,
}

impl<A: Copy> SCanvas<A> {
    /// Highlight the icon slot independently of any neighboring text or menu affordance.
    pub fn icon_highlight(&mut self, mut slot: Rect, icon: Icon, base: Color) -> Color {
        slot.clip(self.draw.clip);
        if !slot.contains(self.pointer) {
            return base;
        }
        self.draw.rounded(slot, Style::HOVER, 4);
        self.hover_icon(slot, icon, 0xffffff);
        0xffffff
    }

    /// Retain the icon and its arranged slot only for the current pointer frame.
    pub fn hover_icon(&mut self, mut anchor: Rect, icon: Icon, tint: Color) {
        anchor.clip(self.draw.clip);
        if anchor.contains(self.pointer) {
            self.hovered_icon = Some(SToolTip {
                icon,
                anchor,
                owner: self.at(self.pointer),
                tint,
                hit_count: self.hits.len(),
            });
        }
    }

    /// Discard a covered toolbar when a higher layer owns the pointer.
    pub fn icon_tip(&self) -> Option<SToolTip<A>> {
        self.hovered_icon.filter(|tip| {
            !self.hits[tip.hit_count..]
                .iter()
                .any(|(r, _)| r.contains(self.pointer))
        })
    }
}

impl<A: Copy> SToolTip<A> {
    /// Keep the panel stationary across the button and flip above bottom-edge tools.
    fn arrange(&self, area: Rect, width: i32, height: i32, gap: i32) -> Rect {
        let x = self.anchor.min.x.min(area.max.x - width).max(area.min.x);
        let below = self.anchor.max.y + gap;
        let above = self.anchor.min.y - gap - height;
        let y = if below + height <= area.max.y {
            below
        } else {
            above.max(area.min.y)
        };
        Rect::new(
            x,
            y,
            (x + width).min(area.max.x),
            (y + height).min(area.max.y),
        )
    }

    /// Draw the command legend on the first hover frame without registering any input targets.
    pub fn paint(&self, ui: &mut SCanvas<A>, title: &str, description: &str) -> Rect {
        let area = ui.draw.bounds;
        let margin = 8;
        let radius = 4u16;
        let gap = margin / 2;
        let icon = FToolBarStyle::VIEWPORT_LAYOUT.icon;
        let leading = icon + margin;
        let available = (area.width() - leading - 2 * margin).clamp(1, 1000);
        let mut lines = Vec::new();
        let mut width = 0;
        let mut height = 0;
        for (text, font) in [(title, Font::NORMAL_BOLD), (description, Font::NORMAL)] {
            if text.is_empty() {
                continue;
            }
            let mut spacing = if lines.is_empty() { 0 } else { gap };
            for line in FSlateTextBlockLayout::wrap(text, available, ui.transform, font) {
                let (w, h, _) = ui.transform.measure(line, font).unwrap_or((
                    line.chars().count() as i32 * font.pixels() as i32,
                    font.pixels() as i32,
                    0,
                ));
                width = width.max(w);
                height += spacing;
                lines.push((line, font, height, h));
                height += h;
                spacing = 0;
            }
        }
        let panel = self.arrange(
            area,
            width + leading + 2 * margin,
            height.max(icon) + 2 * margin,
            gap,
        );
        let saved = ui.draw.clip;
        ui.draw.set_clip(panel);
        ui.draw.rounded(panel, Style::OUTLINE, radius);
        ui.draw.rounded(
            FMargin::symmetric(1, 1).inset(panel),
            Style::PANEL,
            radius - 1,
        );
        let left = panel.min.x + margin;
        let center = panel.min.y + panel.height() / 2;
        let badge = Rect::new(left, center - icon / 2, left + icon, center + icon / 2);
        ui.draw.rounded(badge, Style::DROPDOWN, radius);
        ui.brush(
            left + icon / 2,
            center,
            self.icon,
            self.tint,
            Some(FToolBarStyle::SLIM.icon),
        );
        let top = panel.min.y + (panel.height() - height) / 2;
        for (line, font, offset, h) in lines {
            let y = top + offset;
            ui.label(
                Rect::new(left + leading, y, panel.max.x - margin, y + h),
                line,
                font,
                if offset == 0 {
                    0xffffff
                } else {
                    Style::FOREGROUND
                },
            );
        }
        ui.draw.set_clip(saved);
        panel
    }
}
