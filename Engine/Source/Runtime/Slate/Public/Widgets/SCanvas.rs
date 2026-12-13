use slate_core::{Color, FSlateWindowElementList, Point, Rect};

pub const PANEL: Color = 0x242424;
pub const HEADER: Color = 0x2f2f2f;
pub const BACKGROUND: Color = 0x151515;
pub const RECESSED: Color = 0x1a1a1a;
pub const FG: Color = 0xc0c0c0;
pub const ACCENT: Color = 0x0070e0;
pub const MUTED: Color = 0x969696;

pub struct SCanvas<A> {
    pub draw: FSlateWindowElementList,
    pub pointer: Point,
    hits: Vec<(Rect, A)>,
}

impl<A: Copy> SCanvas<A> {
    /// Arrange a canvas and its hit grid for the current pointer.
    pub fn new(width: i32, height: i32, pointer: Point) -> Self {
        Self {
            draw: FSlateWindowElementList::new(width, height),
            pointer,
            hits: Vec::new(),
        }
    }

    /// Register the visible part of a widget.
    pub fn hit(&mut self, mut rect: Rect, action: A) {
        rect.clip(self.draw.clip);
        self.hits.push((rect, action));
    }

    /// Resolve the topmost interactive widget in reverse paint order.
    pub fn at(&self, point: Point) -> Option<A> {
        self.hits
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(point))
            .map(|(_, action)| *action)
    }

    /// Draw a button with matching hover, selection and input bounds.
    pub fn button(&mut self, rect: Rect, label: &str, action: A, selected: bool) {
        self.hit(rect, action);
        let hovered = rect.contains(self.pointer);
        if selected || hovered {
            self.draw
                .fill(rect, if selected { ACCENT } else { 0x424242 });
        }
        let clip = self.draw.clip;
        let mut text_bounds = rect;
        text_bounds.clip(clip);
        self.draw.set_clip(text_bounds);
        self.draw.text(
            rect.min.x + 8,
            rect.min.y + rect.height() / 2 + 5,
            label,
            14,
            if hovered || selected { 0xffffff } else { FG },
        );
        self.draw.set_clip(clip);
    }

    /// Draw a dock title and its active tab.
    pub fn tab(&mut self, rect: Rect, title: &str, icon: &str) {
        self.draw.fill(rect, BACKGROUND);
        let x = rect.min.x;
        let y = rect.min.y;
        self.draw
            .fill(Rect::new(x, y + 2, x + 157, rect.max.y), PANEL);
        self.draw.text(x + 10, y + 20, icon, 15, FG);
        self.draw.text(x + 33, y + 20, title, 14, 0xe0e0e0);
    }
}
