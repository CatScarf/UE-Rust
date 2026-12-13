use slate::{ACCENT, FG, HEADER, MUTED, PANEL, RECESSED, SCanvas};
use slate_core::{Point, Rect};
pub struct SContentBrowser {
    pub bounds: Rect,
}
impl SContentBrowser {
    /// Show the built-in shape palette and instantiate assets on click.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, spawn: fn(usize) -> A, add: A) {
        let r = self.bounds;
        let y = r.min.y;
        ui.draw.set_clip(r);
        ui.draw.fill(r, PANEL);
        ui.tab(Rect::new(5, y, r.max.x, y + 30), "Content Browser", "▣");
        ui.button(Rect::new(14, y + 35, 96, y + 60), "+   Add", add, false);
        ui.draw
            .text(120, y + 53, "Content    /    Basic Shapes", 14, FG);
        ui.draw
            .fill(Rect::new(10, y + 67, 216, r.max.y - 4), RECESSED);
        ui.draw.text(22, y + 89, "▾   Content", 14, FG);
        ui.draw.fill(Rect::new(11, y + 98, 215, y + 121), ACCENT);
        ui.draw.text(43, y + 115, "▰   Basic Shapes", 14, 0xffffff);
        for (i, name) in ["Cube", "Column", "Platform"].into_iter().enumerate() {
            let x = 233 + i as i32 * 121;
            let top = y + 68;
            let tile = Rect::new(x, top, x + 111, (top + 135).min(r.max.y - 2));
            ui.hit(tile, spawn(i));
            ui.draw.fill(
                tile,
                if tile.contains(ui.pointer) {
                    ACCENT
                } else {
                    HEADER
                },
            );
            let h = (tile.height() - 29).max(4);
            ui.draw
                .fill(Rect::new(x + 3, top + 3, x + 108, top + h), RECESSED);
            Self::icon(
                ui,
                x + 55,
                top + h / 2,
                [26, 15, 35][i].min(h / 3),
                [31, 52, 11][i].min(h / 2),
            );
            ui.draw
                .fill(Rect::new(x + 3, top + h, x + 108, top + h + 2), 0x4ec4bd);
            ui.draw.text(x + 8, top + h + 20, name, 14, FG);
        }
        if r.height() > 230 {
            ui.draw.text(235, r.max.y - 11, "3 items", 13, MUTED);
        }
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Draw the three visible faces of a primitive thumbnail.
    fn icon<A: Copy>(ui: &mut SCanvas<A>, x: i32, y: i32, w: i32, h: i32) {
        let a = Point {
            x: x - w,
            y: y - h / 2,
        };
        let b = Point { x, y: a.y - w / 2 };
        let c = Point { x: x + w, y: a.y };
        let d = Point { x, y: a.y + w / 2 };
        let down = |p: Point| Point { x: p.x, y: p.y + h };
        for (p, q, s, t, color) in [
            (a, b, c, d, 0xe2e4e7),
            (a, d, down(d), down(a), 0xadb5bd),
            (d, c, down(c), down(d), 0x707982),
        ] {
            ui.draw.triangle([p, q, s], color);
            ui.draw.triangle([p, s, t], color);
        }
    }
}
