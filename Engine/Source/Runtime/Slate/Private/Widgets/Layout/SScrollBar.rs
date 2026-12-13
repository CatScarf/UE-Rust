use crate::SCanvas;
use slate_core::{Point, Rect, style::FStyleColors as Style};

#[derive(Clone, Copy)]
pub struct SScrollBar {
    pub track: Rect,
    pub thumb: Rect,
    pub offset: i32,
    pub range: i32,
}

impl SScrollBar {
    pub const THICKNESS: i32 = 8;
    pub const WHEEL_STEP: f32 = 32.0;
    const MIN_THUMB: i32 = 35;

    /// Map the visible content fraction onto the track after reserving the minimum thumb.
    pub fn vertical(view: Rect, content: i32, requested: i32) -> Self {
        let length = view.height().max(0);
        let range = (content - length).max(0);
        let offset = requested.clamp(0, range);
        let mut track = view;
        track.min.x = (track.max.x - Self::THICKNESS).max(view.min.x);
        let mut thumb = track;
        if range > 0 {
            let free = (length - Self::MIN_THUMB).max(0);
            let project = |n: i32| {
                ((i64::from(free) * i64::from(n) + i64::from(content / 2)) / i64::from(content))
                    as i32
            };
            thumb.min.y += project(offset);
            thumb.max.y = track.min.y + length.min(Self::MIN_THUMB) + project(offset + length);
        }
        Self {
            track,
            thumb,
            offset,
            range,
        }
    }

    /// Retain the grab position or center the thumb on a track click.
    pub fn grab(self, p: Point) -> i32 {
        if self.thumb.contains(p) {
            p.y - self.thumb.min.y
        } else {
            self.thumb.height() / 2
        }
    }

    /// Invert thumb movement and clamp it to the scrollable content.
    pub fn drag(self, y: i32, grab: i32) -> i32 {
        let travel = self.track.height() - self.thumb.height();
        if travel <= 0 {
            return self.offset;
        }
        let delta = (y - self.track.min.y - grab).clamp(0, travel);
        ((i64::from(delta) * i64::from(self.range) + i64::from(travel / 2)) / i64::from(travel))
            as i32
    }

    /// Register the entire track only while the content exceeds the viewport.
    pub fn paint<A: Copy>(self, ui: &mut SCanvas<A>, action: A) {
        if self.range == 0 {
            return;
        }
        ui.hit(self.track, action);
        ui.draw.rounded(
            self.thumb,
            if self.track.contains(ui.pointer) {
                Style::FOREGROUND
            } else {
                Style::OUTLINE
            },
            Self::THICKNESS as u16 / 2,
        );
    }
}
