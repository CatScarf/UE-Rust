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

    /// Enclose two nonempty physical regions.
    fn union(a: Rect, b: Rect) -> Rect {
        Rect::new(
            a.min.x.min(b.min.x),
            a.min.y.min(b.min.y),
            a.max.x.max(b.max.x),
            a.max.y.max(b.max.y),
        )
    }

    /// Merge touching coverage without repainting the gap between distant widgets.
    fn add_region(regions: &mut Vec<Rect>, mut next: Rect) {
        let mut i = 0;
        while i < regions.len() {
            let r = regions[i];
            if next.max.x < r.min.x
                || next.min.x > r.max.x
                || next.max.y < r.min.y
                || next.min.y > r.max.y
            {
                i += 1;
                continue;
            }
            regions.swap_remove(i);
            next = Self::union(next, r);
            i = 0;
        }
        regions.push(next);
        // Bound the number of painter-list replays for fragmented changes.
        if regions.len() > 8 {
            let bounds = regions.drain(..).fold(next, Self::union);
            regions.push(bounds);
        }
    }

    /// Compare painter order and return non-overlapping old and new coverage.
    pub fn invalidated(&self, new: &FSlateWindowElementList) -> Vec<Rect> {
        let Some(old) = &self.window else {
            return vec![new.bounds];
        };
        if old.bounds != new.bounds || old.overlay != new.overlay {
            return vec![new.bounds];
        }
        let mut damage = Vec::new();
        let mut add = |(clip, element): &(Rect, Draw)| {
            let mut r = element.coverage(*clip);
            r.clip(new.bounds);
            if r.width() > 0 && r.height() > 0 {
                Self::add_region(&mut damage, r);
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
        if !damage.is_empty() && new.overlay.is_some() {
            vec![new.bounds]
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
            (Self::RoundedBox(a, c, r, alpha, size), Self::RoundedBox(b, d, s, beta, other)) => {
                a == b && c == d && r == s && alpha == beta && size == other
            }
            (Self::OutlinedBox(a, c, e, r, t), Self::OutlinedBox(b, d, f, s, u)) => {
                a == b && c == d && e == f && r == s && t == u
            }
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

    /// Bound geometric primitives in physical pixels while retaining glyph overhang.
    pub fn coverage(&self, mut clip: Rect) -> Rect {
        match self {
            Self::Gradient(r, _)
            | Self::Viewport(r)
            | Self::Brush(r, ..)
            | Self::Image(r, ..)
            | Self::Sprite(r, _)
            | Self::Box(r, _)
            | Self::OutlinedBox(r, ..)
            | Self::RoundedBox(r, ..) => {
                clip.clip(*r);
            }
            Self::Line(a, b, _) => {
                clip.clip(Rect::new(
                    a.x.min(b.x),
                    a.y.min(b.y),
                    a.x.max(b.x).saturating_add(1),
                    a.y.max(b.y).saturating_add(1),
                ));
            }
            Self::Triangle([a, b, c], _) => {
                clip.clip(Rect::new(
                    a.x.min(b.x).min(c.x),
                    a.y.min(b.y).min(c.y),
                    a.x.max(b.x).max(c.x).saturating_add(1),
                    a.y.max(b.y).max(c.y).saturating_add(1),
                ));
            }
            Self::Font(..) | Self::Text(..) => {}
        }
        clip
    }
}
