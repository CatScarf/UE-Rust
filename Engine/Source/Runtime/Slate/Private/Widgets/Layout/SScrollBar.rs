use crate::SCanvas;
use slate_core::{Point, Rect, style::FStyleColors as Style};

#[derive(Clone, Copy)]
pub struct SScrollBar {
    pub track: Rect,
    rail: Rect,
    pub thumb: Rect,
    horizontal: bool,
    pub offset: i32,
    pub range: i32,
}

impl SScrollBar {
    const THICKNESS: i32 = 8;
    const PADDING: i32 = 2;
    pub const SLOT_WIDTH: i32 = Self::THICKNESS + 2 * Self::PADDING;
    pub const WHEEL_STEP: f32 = 32.0;
    const MIN_THUMB: i32 = 35;

    /// Map the visible content fraction onto the track after reserving the minimum thumb.
    pub fn vertical(view: Rect, content: i32, requested: i32) -> Self {
        let length = view.height().max(0);
        let range = (content - length).max(0);
        let offset = requested.clamp(0, range);
        let mut track = view;
        track.min.x = (track.max.x - Self::SLOT_WIDTH).max(view.min.x);
        let mut rail = track;
        let dx = Self::PADDING.min(track.width() / 2);
        let dy = Self::PADDING.min(length / 2);
        rail.min.x += dx;
        rail.max.x -= dx;
        rail.min.y += dy;
        rail.max.y -= dy;
        let mut thumb = rail;
        if range > 0 {
            let free = (rail.height() - Self::MIN_THUMB).max(0);
            let project = |n: i32| {
                ((i64::from(free) * i64::from(n) + i64::from(content / 2)) / i64::from(content))
                    as i32
            };
            thumb.min.y += project(offset);
            thumb.max.y =
                rail.min.y + rail.height().min(Self::MIN_THUMB) + project(offset + length);
        }
        Self {
            track,
            horizontal: false,
            rail,
            thumb,
            offset,
            range,
        }
    }

    /// Project the same thumb sizing policy along the horizontal axis.
    pub fn horizontal(view: Rect, content: i32, requested: i32) -> Self {
        let transpose = |r: Rect| Rect::new(r.min.y, r.min.x, r.max.y, r.max.x);
        let bar = Self::vertical(transpose(view), content, requested);
        Self {
            track: transpose(bar.track),
            horizontal: true,
            thumb: transpose(bar.thumb),
            rail: transpose(bar.rail),
            ..bar
        }
    }

    /// Preserve the original horizontal thumb grab position.
    pub fn grab_x(self, p: Point) -> i32 {
        if self.thumb.contains(p) {
            p.x - self.thumb.min.x
        } else {
            self.thumb.width() / 2
        }
    }

    /// Convert horizontal travel to a bounded content offset.
    pub fn drag_x(self, x: i32, grab: i32) -> i32 {
        let travel = self.rail.width() - self.thumb.width();
        if travel <= 0 {
            return self.offset;
        }
        let delta = (x - self.rail.min.x - grab).clamp(0, travel);
        ((i64::from(delta) * i64::from(self.range) + i64::from(travel / 2)) / i64::from(travel))
            as i32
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
        let travel = self.rail.height() - self.thumb.height();
        if travel <= 0 {
            return self.offset;
        }
        let delta = (y - self.rail.min.y - grab).clamp(0, travel);
        ((i64::from(delta) * i64::from(self.range) + i64::from(travel / 2)) / i64::from(travel))
            as i32
    }

    /// Register the entire track only while the content exceeds the viewport.
    pub fn paint<A: Copy>(self, ui: &mut SCanvas<A>, action: A) {
        self.paint_extent(ui, action, 0.);
    }

    /// Resolve the fractional track geometry before snapping the thumb to the desktop.
    pub fn paint_extent<A: Copy>(self, ui: &mut SCanvas<A>, action: A, remainder: f32) {
        if self.range == 0 {
            return;
        }
        let length = |r: Rect| {
            if self.horizontal {
                r.width()
            } else {
                r.height()
            }
        };
        let origin = |r: Rect| if self.horizontal { r.min.x } else { r.min.y };
        let visible = (length(self.track) as f32 + remainder).max(0.);
        let content = (length(self.track) + self.range) as f32;
        let rail = (length(self.rail) as f32 + remainder).max(0.);
        let minimum = rail.min(Self::MIN_THUMB as f32);
        let biased = rail - minimum;
        let start = biased * (self.offset as f32 / content).min((1. - visible / content).max(0.));
        let size = minimum + biased * (visible / content).min(1.);
        let leading = start - (origin(self.thumb) - origin(self.rail)) as f32;
        let trailing = leading + size - length(self.thumb) as f32;
        ui.hit(self.track, action);
        let index = ui.draw.elements.len();
        let hover = self.track.contains(ui.pointer);
        ui.draw.rounded_tint(
            self.thumb,
            if self.thumb.contains(ui.pointer) {
                Style::HOVER2
            } else {
                Style::HOVER
            },
            Self::THICKNESS as u16 / 2,
            if hover {
                255
            } else {
                (0.75_f32 * 255.).round() as u8
            },
        );
        if self.horizontal {
            ui.draw.arrange_range(index..index + 1, leading, trailing);
        } else {
            ui.draw.arrange_vertical(index, leading, trailing);
        }
    }
}
