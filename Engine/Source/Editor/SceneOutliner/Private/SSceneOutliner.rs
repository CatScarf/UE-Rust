use slate::{FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::Rect;
pub struct SSceneOutliner<'a> {
    pub world: &'a ue_engine::UWorld,
    pub selected: Option<usize>,
    pub scroll: usize,
}
impl SSceneOutliner<'_> {
    /// Arrange the world hierarchy within its dock bounds.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        select: fn(usize) -> A,
        toggle: fn(usize) -> A,
        scroll: fn(i32) -> A,
    ) {
        let x = r.min.x;
        let y = r.min.y;
        let right = r.max.x;
        let split = r.max.y;
        ui.draw.fill(r, PANEL);
        ui.tab(Rect::new(x, y, right, y + 29), "Outliner", "☷");
        ui.draw.fill(Rect::new(x, y + 36, right, y + 60), HEADER);
        ui.draw.text(x + 30, y + 53, "Item Label", 13, FG);
        ui.draw.text(right - 117, y + 53, "Type", 13, FG);
        let title = self.world.map_name.as_deref().unwrap_or("Untitled");
        ui.draw.text(
            x + 12,
            y + 80,
            format!("▾   {title} (Editor)"),
            14,
            0xe2e2e2,
        );
        ui.draw.set_clip(Rect::new(x, y + 85, right, split - 30));
        for (i, a) in self.world.actors.iter().enumerate().skip(self.scroll) {
            let top = y + 86 + (i - self.scroll) as i32 * 24;
            if top + 24 > split - 30 {
                break;
            }
            ui.button(
                Rect::new(x + 42, top, right - 119, top + 24),
                &a.label,
                select(i),
                Some(i) == self.selected,
            );
            if self.world.has_bounds(i) {
                ui.button(
                    Rect::new(x + 1, top, x + 40, top + 24),
                    if a.visible { "●" } else { "○" },
                    toggle(i),
                    false,
                );
            }
            let kind = self
                .world
                .partition
                .as_ref()
                .map_or("Box", |p| p.actors[i].class.as_str());
            ui.draw.text(right - 117, top + 17, kind, 13, FG);
        }
        ui.draw.set_clip(ui.draw.bounds);
        let count = self.world.actors.iter().filter(|a| a.visible).count();
        ui.draw.text(
            x + 10,
            split - 11,
            format!("{} actors    •    {count} visible", self.world.actors.len()),
            13,
            MUTED,
        );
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
    }
}
