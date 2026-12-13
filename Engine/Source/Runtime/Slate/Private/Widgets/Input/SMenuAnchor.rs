use slate_core::Rect;

#[derive(Clone, Copy, PartialEq)]
pub enum EMenuPlacement {
    BelowAnchor,
    ComboBoxRight,
    MenuRight,
}

#[derive(Clone, Copy)]
pub struct SMenuAnchor {
    pub rect: Rect,
    pub placement: EMenuPlacement,
}

impl SMenuAnchor {
    /// Prefer the requested side, flip to an available side and clamp to the work area.
    pub fn arrange(self, area: Rect, width: i32, height: i32) -> Rect {
        let anchor = self.rect;
        let width = width.min(area.width()).max(0);
        let height = height.min(area.height()).max(0);
        let right = anchor.max.x;
        let left = anchor.min.x - width;
        let down = anchor.max.y;
        let up = anchor.min.y - height;
        let below = down + height <= area.max.y;
        let beside = self.placement == EMenuPlacement::MenuRight;
        let (x, y) = if beside || (!below && up < area.min.y) {
            let x = if right + width <= area.max.x || left < area.min.x {
                right
            } else {
                left
            };
            (x, if beside { anchor.min.y } else { down })
        } else {
            let x = if self.placement == EMenuPlacement::ComboBoxRight {
                right - width
            } else {
                anchor.min.x
            };
            (x, if below { down } else { up })
        };
        let x = x.clamp(area.min.x, area.max.x - width);
        let y = y.clamp(area.min.y, area.max.y - height);
        Rect::new(x, y, x + width, y + height)
    }
}
