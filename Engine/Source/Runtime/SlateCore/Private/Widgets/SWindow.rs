use crate::{
    FSlateWindowElementList, Rect, app_style::FAppStyle, layout::FMargin,
    style::FStyleColors as Style,
};

pub struct SWindow;

impl SWindow {
    /// Reserve the non-maximized editor border before arranging the title bar and client.
    pub fn client(bounds: Rect) -> Rect {
        FAppStyle::WINDOW_BORDER.inset(bounds)
    }

    /// Maximized borderless windows already occupy the monitor work area.
    pub fn client_area(bounds: Rect, maximized: bool) -> Rect {
        if maximized {
            bounds
        } else {
            Self::client(bounds)
        }
    }

    /// Layer the Starship border and inset outline underneath the window content.
    pub fn paint_frame(draw: &mut FSlateWindowElementList) {
        let bounds = draw.bounds;
        let outline = FMargin::symmetric(2, 2).inset(bounds);
        let client = Self::client(bounds);
        let saved = draw.clip;
        // Avoid shading the entire client twice behind opaque content.
        for mut strip in [
            Rect::new(bounds.min.x, bounds.min.y, bounds.max.x, client.min.y),
            Rect::new(bounds.min.x, client.max.y, bounds.max.x, bounds.max.y),
            Rect::new(bounds.min.x, client.min.y, client.min.x, client.max.y),
            Rect::new(client.max.x, client.min.y, bounds.max.x, client.max.y),
        ] {
            strip.clip(saved);
            draw.set_clip(strip);
            draw.outlined_box(bounds, Style::RECESSED, Style::WINDOW_BORDER, 2., 2.);
            draw.outlined_box(outline, Style::RECESSED, Style::INPUT_OUTLINE, 2., 1.);
        }
        draw.set_clip(saved);
    }
}
