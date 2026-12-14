use slate::{PANEL, SCanvas};
use slate_core::{FSlateDrawElement, Rect, app_style::FAppStyle, style::FStyleColors};
use std::time::Instant;

#[derive(Clone, Copy)]
pub struct SDrawerOverlay {
    pub content: Rect,
    pub handle: Rect,
    shadow: Rect,
    clip: Rect,
}

impl SDrawerOverlay {
    /// Paint the external nine-slice shadow before the overlay and register the resize strip.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, resize: A, dragging: bool) {
        let saved = ui.draw.clip;
        let mut clip = self.clip;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        ui.hit(self.handle, resize);
        if let Some(brush) = FAppStyle::brush("StatusBar.DrawerShadow") {
            ui.draw
                .elements
                .push((clip, FSlateDrawElement::Brush(self.shadow, brush, 0xffffff)));
        }
        ui.draw.rounded(self.content, PANEL, 5);
        if dragging || self.handle.contains(ui.pointer) {
            ui.draw.fill(self.handle, FStyleColors::PRIMARY_HOVER);
        }
        ui.draw.set_clip(saved);
    }
}

pub struct SWidgetDrawer {
    fraction: f32,
    grab: Option<(i32, f32)>,
    opened: Option<Instant>,
    progress: f32,
}

impl Default for SWidgetDrawer {
    /// Initialize the unsized drawer at the standard window fraction.
    fn default() -> Self {
        Self {
            fraction: 0.33,
            grab: None,
            opened: None,
            progress: 1.,
        }
    }
}

impl SWidgetDrawer {
    /// Start the opening curve when the drawer is summoned.
    pub fn summon(&mut self, now: Instant) {
        self.opened = Some(now);
        self.grab = None;
        self.progress = 0.;
    }

    /// Advance the quadratic ease-out independently of the viewport frame rate.
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.opened else {
            return false;
        };
        let t = (now.saturating_duration_since(start).as_secs_f32() / 0.15).min(1.);
        self.progress = t * (2. - t);
        if t >= 1. {
            self.opened = None;
        }
        self.opened.is_some()
    }

    /// Keep the minimum tied to the status strip and its window border.
    fn limits(window: Rect, bar: Rect) -> (i32, i32) {
        let min = (window.max.y - bar.min.y).max(0);
        let max = ((window.height() as f32 * 0.90).round() as i32).max(min);
        (min, max)
    }

    /// Arrange the shadow, resize grip and drawer in logical window coordinates.
    pub fn arrange(&self, window: Rect, bar: Rect) -> SDrawerOverlay {
        let (min, max) = Self::limits(window, bar);
        let height = ((window.height() as f32 * self.fraction).round() as i32).clamp(min, max);
        let visible = ((height as f32 * self.progress).round() as i32).clamp(min, height);
        let top = bar.min.y - visible;
        let x = window.min.x + 20;
        let right = (window.max.x - 20).max(x);
        let bottom = top + height;
        SDrawerOverlay {
            content: Rect::new(x, top, right, bottom),
            handle: Rect::new(x, top - 5, right, top),
            shadow: Rect::new(x - 10, top - 20, right + 10, bottom),
            clip: Rect::new(window.min.x, window.min.y, window.max.x, bar.min.y),
        }
    }

    /// Freeze the initial grab position so pointer movement does not accumulate rounding.
    pub fn begin_resize(&mut self, y: i32) {
        self.opened = None;
        self.progress = 1.;
        self.grab = Some((y, self.fraction));
    }

    /// Track resizing without changing the dock layout.
    pub fn resize(&mut self, window: Rect, bar: Rect, y: i32) -> bool {
        let Some((start, initial)) = self.grab else {
            return false;
        };
        let (min, max) = Self::limits(window, bar);
        let h = window.height().max(1) as f32;
        let height = (initial * h).clamp(min as f32, max as f32) + (start - y) as f32;
        self.fraction = height.clamp(min as f32, max as f32) / h;
        true
    }

    /// Restore the starting size if capture was interrupted.
    pub fn end_resize(&mut self, cancel: bool) {
        if let Some((_, initial)) = self.grab.take()
            && cancel
        {
            self.fraction = initial;
        }
    }

    /// Keep the grip highlighted beyond its narrow hit rectangle during capture.
    pub fn resizing(&self) -> bool {
        self.grab.is_some()
    }
}
