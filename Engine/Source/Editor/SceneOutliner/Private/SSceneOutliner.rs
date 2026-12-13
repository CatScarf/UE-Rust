use slate::{FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::{Point, Rect};

pub struct SSceneOutliner<'a> {
    pub world: &'a ue_engine::UWorld,
    pub selected: Option<usize>,
    pub scroll: usize,
    pub search: &'a slate::SSearchBox,
    pub collapsed: bool,
    pub drawable_only: bool,
}

impl SSceneOutliner<'_> {
    /// Resolve the type column for a native descriptor or a transient actor.
    fn kind(&self, i: usize) -> &str {
        self.world
            .partition
            .as_ref()
            .map_or("Box", |p| p.actors[i].class.as_str())
    }

    /// Retain world row indices while matching actor labels and classes.
    pub fn rows(&self) -> Vec<usize> {
        let query = self.search.text().to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        self.world
            .actors
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                if self.drawable_only && !self.world.has_bounds(i) {
                    return None;
                }
                if terms.is_empty() {
                    return Some(i);
                }
                let text = format!("{} {}", a.label, self.kind(i)).to_lowercase();
                terms.iter().all(|s| text.contains(s)).then_some(i)
            })
            .collect()
    }

    /// Draw the visibility control using line segments and a central pupil.
    fn eye<A: Copy>(ui: &mut SCanvas<A>, x: i32, y: i32, visible: bool) {
        let c = if visible { FG } else { MUTED };
        for s in [-1, 1] {
            ui.draw.line(x - 7, y, x - 3, y + s * 4, c);
            ui.draw.line(x - 3, y + s * 4, x + 3, y + s * 4, c);
            ui.draw.line(x + 3, y + s * 4, x + 7, y, c);
        }
        if visible {
            ui.draw.fill(Rect::new(x - 2, y - 2, x + 3, y + 3), c);
        } else {
            ui.draw.line(x - 6, y + 6, x + 6, y - 6, c);
        }
    }

    /// Paint a mesh silhouette with independent top and side faces.
    fn cube<A: Copy>(ui: &mut SCanvas<A>, x: i32, y: i32) {
        let p = |dx, dy| Point {
            x: x + dx,
            y: y + dy,
        };
        let a = p(-7, -3);
        let b = p(7, -3);
        let c = p(0, 0);
        let d = p(0, 8);
        for (q, r, s, t, color) in [
            (a, p(0, -7), b, c, 0xd2d7de),
            (a, c, d, p(-7, 4), 0x939ca5),
            (c, b, p(7, 4), d, 0x636f7d),
        ] {
            ui.draw.triangle([q, r, s], color);
            ui.draw.triangle([q, s, t], color);
        }
    }

    /// Arrange the filter bar and paint visible hierarchy rows inside the dock.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        select: fn(usize) -> A,
        toggle: fn(usize) -> A,
        scroll: fn(i32) -> A,
        actions: [A; 4],
    ) {
        let (x, y, right, split) = (r.min.x, r.min.y, r.max.x, r.max.y);
        let column = (r.width() / 4).clamp(54, 125);
        let rows = self.rows();
        ui.draw.set_clip(r);
        ui.draw.fill(r, PANEL);
        ui.button(
            Rect::new(x + 5, y + 33, x + 42, y + 58),
            "≡",
            actions[3],
            self.drawable_only,
        );
        self.search.paint(
            ui,
            Rect::new(x + 47, y + 33, right - 7, y + 58),
            if r.width() < 320 {
                "Search..."
            } else {
                "Search Outliner"
            },
            actions[0],
            actions[1],
        );
        ui.draw.fill(Rect::new(x, y + 64, right, y + 88), HEADER);
        Self::eye(ui, x + 16, y + 76, true);
        ui.draw.text(x + 42, y + 81, "Item Label", 13, FG);
        ui.draw.text(right - column + 8, y + 81, "Type", 13, FG);
        for sx in [x + 32, right - column] {
            ui.draw
                .fill(Rect::new(sx, y + 66, sx + 1, y + 86), 0x414141);
        }
        let title = self.world.map_name.as_deref().unwrap_or("Untitled");
        let marker = if self.collapsed { "▸" } else { "▾" };
        ui.button(
            Rect::new(x + 27, y + 88, right, y + 110),
            &format!("{marker}    {title} (Editor)"),
            actions[2],
            false,
        );
        let capacity = ((r.height() - 140) / 23).max(0) as usize;
        let start = self.scroll.min(rows.len().saturating_sub(capacity));
        ui.draw.set_clip(Rect::new(x, y + 110, right, split - 30));
        for (row, &i) in rows
            .iter()
            .skip(start)
            .take(if self.collapsed { 0 } else { capacity })
            .enumerate()
        {
            let a = &self.world.actors[i];
            let top = y + 110 + row as i32 * 23;
            let body = Rect::new(x, top, right, top + 23);
            let selected = Some(i) == self.selected;
            if selected || body.contains(ui.pointer) {
                ui.draw
                    .fill(body, if selected { slate::ACCENT } else { 0x393939 });
            }
            ui.hit(body, select(i));
            if self.world.has_bounds(i) {
                ui.hit(Rect::new(x, top, x + 32, top + 23), toggle(i));
                Self::eye(ui, x + 16, top + 11, a.visible);
            }
            let kind = self.kind(i);
            if matches!(kind, "StaticMeshActor" | "Box") {
                Self::cube(ui, x + 58, top + 11);
            } else {
                ui.draw.text(x + 52, top + 16, "◆", 12, 0x76a4cc);
            }
            ui.draw
                .set_clip(Rect::new(x + 70, top, right - column, top + 23));
            ui.draw.text(
                x + 72,
                top + 16,
                &a.label,
                14,
                if selected { 0xffffff } else { FG },
            );
            ui.draw
                .set_clip(Rect::new(right - column + 1, top, right, top + 23));
            ui.draw.text(
                right - column + 8,
                top + 16,
                kind,
                13,
                if selected { 0xffffff } else { FG },
            );
            ui.draw.set_clip(Rect::new(x, y + 110, right, split - 30));
        }
        ui.draw.set_clip(r);
        let total = self.world.actors.len();
        let caption = if self.search.text().is_empty() && !self.drawable_only {
            let visible = self.world.actors.iter().filter(|a| a.visible).count();
            format!("{total} actors ({visible} visible)")
        } else {
            format!("Showing {} of {total} actors", rows.len())
        };
        ui.draw.text(x + 10, split - 11, caption, 13, MUTED);
        ui.button(
            Rect::new(right - 67, split - 29, right - 35, split - 3),
            "▲",
            scroll(-1),
            false,
        );
        ui.button(
            Rect::new(right - 35, split - 29, right, split - 3),
            "▼",
            scroll(1),
            false,
        );
        ui.draw.set_clip(ui.draw.bounds);
    }
}
