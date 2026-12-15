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
    pub fn icon_highlight(&mut self, slot: Rect, icon: Icon, base: Color) -> Color {
        if !slot.contains(self.pointer) || !self.draw.clip.contains(self.pointer) {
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
            self.icon_caption = None;
            self.hovered_icon = Some(SToolTip {
                icon,
                anchor,
                owner: self.at(self.pointer),
                tint,
                hit_count: self.hits.len(),
            });
        }
    }

    /// Retain the widget's localized caption only for the hovered icon.
    pub fn captioned_highlight(
        &mut self,
        slot: Rect,
        icon: Icon,
        tint: Color,
        caption: &str,
    ) -> Color {
        let color = self.icon_highlight(slot, icon, tint);
        if slot.contains(self.pointer) && self.draw.clip.contains(self.pointer) {
            self.icon_caption = Some(caption.to_owned());
        }
        color
    }

    /// Keep the hit area accessible while limiting hover feedback to the centered icon slot.
    pub fn legend_button(
        &mut self,
        rect: Rect,
        brush: &'static str,
        action: A,
        active: bool,
        caption: impl FnOnce() -> String,
    ) {
        let Some(image) = slate_core::app_style::FAppStyle::brush(brush) else {
            return;
        };
        let mut clip = rect;
        clip.clip(self.draw.clip);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        self.hit(rect, action);
        let icon = Icon::Named(brush);
        let x = rect.min.x + rect.width() / 2;
        let y = rect.min.y + rect.height() / 2;
        let side = rect.width().min(rect.height()).min(image.size + 4);
        let left = x - side / 2;
        let top = y - side / 2;
        let slot = Rect::new(left, top, left + side, top + side);
        let hover = clip.contains(self.pointer);
        if hover || active {
            let tint = match (active, hover) {
                (true, true) => Style::PRIMARY_HOVER,
                (true, false) => Style::PRIMARY,
                _ => Style::HOVER,
            };
            self.draw.rounded(slot, tint, 4);
        }
        let tint = if hover || active {
            0xffffff
        } else {
            Style::FOREGROUND
        };
        if hover {
            self.hover_icon(rect, icon, tint);
            self.icon_caption = Some(caption());
        }
        self.brush(x, y, icon, tint, Some(image.size.min(side)));
    }

    /// Center a named widget brush inside its interactive slot.
    pub fn captioned_icon(&mut self, slot: Rect, icon: Icon, tint: Color, caption: &str) {
        let color = self.captioned_highlight(slot, icon, tint, caption);
        self.icon(
            slot.min.x + slot.width() / 2,
            slot.min.y + slot.height() / 2,
            icon,
            color,
        );
    }

    /// Draw the owning widget's label without duplicating its lookup in the editor.
    pub fn paint_icon_caption(&mut self, tip: SToolTip<A>) -> bool {
        let Some(label) = self.icon_caption.take() else {
            return false;
        };
        tip.paint(self, &label, "");
        self.icon_caption = Some(label);
        true
    }

    /// Highlight a visible billboard behind its artwork and repeat the original image in the legend.
    pub fn sprite_legend<'a>(
        &mut self,
        physical: slate_core::Point,
        accepts: impl FnMut(Rect, &std::sync::Arc<slate_core::FObjectThumbnail>) -> bool,
        caption: impl FnOnce(A) -> Option<(Icon, &'a str, &'a str)>,
    ) -> Option<Rect> {
        if self.sprites.is_empty() || self.icon_tip().is_some() {
            return None;
        }
        let index = self.hit_index(physical, accepts)?;
        let proxy = self.sprites.iter().find(|s| s.index == index)?;
        let (anchor, owner) = self.hits[index];
        let (icon, title, description) = caption(owner)?;
        let image = proxy.source.clone();
        let element = proxy.element;
        let clip = proxy
            .scene_clip
            .or_else(|| self.draw.elements.get(element).map(|e| e.0))?;
        if proxy.scene_clip.is_some() {
            let r = proxy.bounds;
            let outer = Rect::new(r.min.x - 1, r.min.y - 1, r.max.x + 1, r.max.y + 1);
            for mut edge in [
                Rect::new(outer.min.x, outer.min.y, outer.max.x, r.min.y),
                Rect::new(outer.min.x, r.max.y, outer.max.x, outer.max.y),
                Rect::new(outer.min.x, r.min.y, r.min.x, r.max.y),
                Rect::new(r.max.x, r.min.y, outer.max.x, r.max.y),
            ] {
                edge.clip(clip);
                self.draw.elements.insert(
                    element,
                    (
                        edge,
                        slate_core::FSlateDrawElement::rounded(outer, Style::HOVER, 4, 255),
                    ),
                );
            }
        } else {
            self.draw.elements.insert(
                element,
                (
                    clip,
                    slate_core::FSlateDrawElement::rounded(proxy.bounds, Style::HOVER, 4, 255),
                ),
            );
        }
        let inserted = if proxy.scene_clip.is_some() { 4 } else { 1 };
        if let Some((first, _, _)) = &mut self.draw.overlay
            && *first > element
        {
            *first += inserted;
        }
        for other in &mut self.sprites {
            if other.element >= element {
                other.element += inserted;
            }
        }
        let tip = SToolTip {
            icon,
            owner: Some(owner),
            anchor,
            tint: 0xffffff,
            hit_count: self.hits.len(),
        };
        Some(tip.paint_with_image(self, title, description, Some(&image)))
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

    /// Fit a decoded package thumbnail into a brush slot without changing its aspect ratio.
    pub fn thumbnail(
        ui: &mut SCanvas<A>,
        slot: Rect,
        source: &std::sync::Arc<slate_core::FObjectThumbnail>,
    ) {
        if slot.width() <= 0 || slot.height() <= 0 || source.width == 0 || source.height == 0 {
            return;
        }
        let scale = (slot.width() as f32 / source.width as f32)
            .min(slot.height() as f32 / source.height as f32);
        let width = (source.width as f32 * scale).round() as i32;
        let height = (source.height as f32 * scale).round() as i32;
        let left = slot.min.x + (slot.width() - width) / 2;
        let top = slot.min.y + (slot.height() - height) / 2;
        ui.draw.image(
            Rect::new(left, top, left + width, top + height),
            source.clone(),
        );
    }

    /// Draw the command legend on the first hover frame without registering any input targets.
    pub fn paint(&self, ui: &mut SCanvas<A>, title: &str, description: &str) -> Rect {
        self.paint_with_image(ui, title, description, None)
    }

    /// Reuse an asset's own thumbnail for the legend when the package supplies one.
    pub fn paint_with_image(
        &self,
        ui: &mut SCanvas<A>,
        title: &str,
        description: &str,
        image: Option<&std::sync::Arc<slate_core::FObjectThumbnail>>,
    ) -> Rect {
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
        if let Some(source) = image {
            Self::thumbnail(ui, badge, source);
        } else {
            ui.brush(
                left + icon / 2,
                center,
                self.icon,
                self.tint,
                Some(FToolBarStyle::SLIM.icon),
            );
        }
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
