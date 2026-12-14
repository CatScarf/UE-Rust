use super::{FSlateDrawElement as Draw, FSlateWindowElementList, Rect};
use std::sync::Arc;

#[derive(Default)]
pub struct FSlateCachedElementData {
    window: Option<FSlateWindowElementList>,
}

impl FSlateCachedElementData {
    /// Drop retained painting state before a fallible repaint.
    pub fn clear(&mut self) {
        self.window = None;
    }

    /// Retain the original immutable draw commands without copying strings or image data.
    pub fn store(&mut self, list: FSlateWindowElementList) {
        self.window = Some(list);
    }

    /// Compare painter order and bound the union of old and new coverage.
    pub fn invalidated(&self, new: &FSlateWindowElementList) -> Option<Rect> {
        let Some(old) = &self.window else {
            return Some(new.bounds);
        };
        if old.bounds != new.bounds || old.overlay != new.overlay {
            return Some(new.bounds);
        }
        let mut damage: Option<Rect> = None;
        let mut add = |(clip, element): &(Rect, Draw)| {
            let mut r = element.coverage(*clip);
            r.clip(new.bounds);
            if r.width() > 0 && r.height() > 0 {
                let a = damage.get_or_insert(r);
                a.min.x = a.min.x.min(r.min.x);
                a.min.y = a.min.y.min(r.min.y);
                a.max.x = a.max.x.max(r.max.x);
                a.max.y = a.max.y.max(r.max.y);
            }
        };
        let same = |(a, b): (&(Rect, Draw), &(Rect, Draw))| a.0 == b.0 && a.1.same_paint(&b.1);
        let a = &old.elements;
        let b = &new.elements;
        if a.len() == b.len() {
            for (left, right) in a.iter().zip(b) {
                if !same((left, right)) {
                    add(left);
                    add(right);
                }
            }
        } else {
            let start = a.iter().zip(b).take_while(|pair| same(*pair)).count();
            let end = a[start..]
                .iter()
                .rev()
                .zip(b[start..].iter().rev())
                .take_while(|pair| same(*pair))
                .count();
            for item in a[start..a.len() - end]
                .iter()
                .chain(&b[start..b.len() - end])
            {
                add(item);
            }
        }
        // A translucent overlay depends on the complete backdrop at its insertion index.
        if damage.is_some() && new.overlay.is_some() {
            Some(new.bounds)
        } else {
            damage
        }
    }
}

impl Draw {
    /// Compare immutable resource identity instead of scanning compressed thumbnail bytes.
    fn same_paint(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Gradient(a, g), Self::Gradient(b, h)) => a == b && g == h,
            (Self::Viewport(a), Self::Viewport(b)) => a == b,
            (Self::Box(a, c), Self::Box(b, d)) => a == b && c == d,
            (Self::RoundedBox(a, c, r), Self::RoundedBox(b, d, s)) => a == b && c == d && r == s,
            (Self::Brush(a, g, c), Self::Brush(b, h, d)) => a == b && g == h && c == d,
            (Self::Image(a, g, c), Self::Image(b, h, d)) => a == b && c == d && Arc::ptr_eq(g, h),
            (Self::Sprite(a, g), Self::Sprite(b, h)) => a == b && Arc::ptr_eq(g, h),
            (Self::Triangle(a, c), Self::Triangle(b, d)) => a == b && c == d,
            (Self::Line(a, p, c), Self::Line(b, q, d)) => a == b && p == q && c == d,
            (Self::Font(a, t, f, c), Self::Font(b, u, g, d)) => {
                a == b && c == d && f == g && t == u
            }
            (Self::Text(a, t, f, c), Self::Text(b, u, g, d)) => {
                a == b && c == d && f == g && t == u
            }
            _ => false,
        }
    }

    /// Use the parent clip for glyph overhang and primitives without explicit bounds.
    fn coverage(&self, mut clip: Rect) -> Rect {
        match self {
            Self::Gradient(r, _)
            | Self::Viewport(r)
            | Self::Brush(r, ..)
            | Self::Image(r, ..)
            | Self::Sprite(r, _)
            | Self::Box(r, _)
            | Self::RoundedBox(r, ..) => {
                clip.clip(*r);
            }
            Self::Line(..) | Self::Triangle(..) | Self::Font(..) | Self::Text(..) => {}
        }
        clip
    }
}
