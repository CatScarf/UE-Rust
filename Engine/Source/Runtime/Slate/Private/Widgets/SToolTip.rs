use crate::SCanvas;
use slate_core::font::FSlateFontInfo;
use slate_core::style::FStyleColors as Style;
use slate_core::{Point, Rect};
use std::time::{Duration, Instant};

pub struct SToolTip<A> {
    owner: A,
    text: &'static str,
    summoned: Instant,
}

impl<A: Copy + PartialEq> SToolTip<A> {
    const DELAY: Duration = Duration::from_millis(150);
    const INTRO: Duration = Duration::from_millis(100);
    const FONT: FSlateFontInfo = FSlateFontInfo {
        points: 9,
        ..FSlateFontInfo::NORMAL
    };

    /// Preserve the summon time while moving inside one widget.
    pub fn update(active: &mut Option<Self>, target: Option<(A, &'static str)>, now: Instant) {
        if let Some((owner, text)) = target {
            if !active.as_ref().is_some_and(|tip| tip.owner == owner) {
                *active = Some(Self {
                    owner,
                    text,
                    summoned: now,
                });
            }
        } else {
            *active = None;
        }
    }

    /// Request paints only during the initial delay and transition.
    pub fn animating(&self, now: Instant) -> bool {
        now.duration_since(self.summoned) < Self::DELAY + Self::INTRO
    }

    /// Fit the non-interactive window next to the cursor, flipping above near the lower edge.
    fn arrange(&self, ui: &SCanvas<A>, width: i32, height: i32, opacity: f32) -> Rect {
        let area = ui.draw.bounds;
        let slide = (1.0 - opacity).powi(3);
        let offset = ui.transform.local(Point {
            x: (12.0 + slide * 30.0).round() as i32,
            y: (8.0 + slide * 5.0).round() as i32,
        });
        let x = (ui.pointer.x + offset.x)
            .min(area.max.x - width)
            .max(area.min.x);
        let mut y = ui.pointer.y + offset.y;
        if y + height > area.max.y {
            y = (ui.pointer.y - offset.y - height).max(area.min.y);
        }
        Rect::new(x, y, x + width, y + height)
    }

    /// Paint the complete tooltip last without adding it to the hit grid.
    pub fn paint(&self, ui: &mut SCanvas<A>, now: Instant) {
        let elapsed = now.duration_since(self.summoned);
        if elapsed <= Self::DELAY || ui.at(ui.pointer) != Some(self.owner) {
            return;
        }
        let opacity = ((elapsed - Self::DELAY).as_secs_f32() / Self::INTRO.as_secs_f32()).min(1.0);
        let mut width = 0;
        let mut height = 0;
        let mut lines = Vec::new();
        for line in self.text.lines() {
            let (w, h, _) = ui.transform.measure(line, Self::FONT).unwrap_or((
                line.chars().count() as i32 * 7,
                Self::FONT.pixels() as i32,
                0,
            ));
            width = width.max(w);
            height += h;
            lines.push((line, h));
        }
        let margin = 8;
        let rect = self.arrange(ui, width + 2 * margin, height + 2 * margin, opacity);
        if opacity < 1.0 {
            ui.draw.overlay = Some((
                ui.draw.elements.len(),
                rect,
                (opacity * 255.0).round() as u8,
            ));
        }
        let saved = ui.draw.clip;
        ui.draw.set_clip(rect);
        ui.draw.fill(rect, Style::OUTLINE);
        ui.draw.fill(
            slate_core::layout::FMargin::symmetric(1, 1).inset(rect),
            Style::DROPDOWN,
        );
        let x = rect.min.x + margin;
        let mut y = rect.min.y + margin;
        for (line, h) in lines {
            ui.label(
                Rect::new(x, y, x + width, y + h),
                line,
                Self::FONT,
                Style::FOREGROUND,
            );
            y += h;
        }
        ui.draw.set_clip(saved);
    }
}
