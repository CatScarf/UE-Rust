use slate::{FG, HEADER, MUTED, RECESSED, SCanvas};
use slate_core::Rect;
pub struct SDetailsView<'a> {
    pub actor: Option<(usize, &'a ue_engine::AActor)>,
}
impl SDetailsView<'_> {
    /// Expose each coordinate as a pair of incremental transform actions.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        movement: fn(usize, i32) -> A,
        toggle: fn(usize) -> A,
    ) {
        let (x, y, right) = (r.min.x, r.min.y, r.max.x);
        ui.draw.set_clip(r);
        ui.tab(Rect::new(x, y, right, y + 30), "Details", "☰");
        if let Some((index, actor)) = self.actor {
            ui.draw.text(
                x + 16,
                y + 57,
                format!("◆    {}", actor.label),
                16,
                0xe1e1e1,
            );
            ui.draw
                .fill(Rect::new(x + 8, y + 69, right - 8, y + 118), RECESSED);
            ui.draw.text(x + 22, y + 89, "▾   Root", 14, FG);
            ui.draw.text(x + 53, y + 110, "Box", 14, FG);
            ui.draw.fill(Rect::new(x, y + 133, right, y + 159), HEADER);
            ui.draw.text(x + 10, y + 151, "▾   Transform", 14, 0xdddddd);
            for (axis, color) in [0xea5159, 0x83c744, 0x318ee8].into_iter().enumerate() {
                let top = y + 166 + axis as i32 * 33;
                ui.draw.text(
                    x + 16,
                    top + 19,
                    ["Location X", "Location Y", "Location Z"][axis],
                    14,
                    FG,
                );
                ui.draw
                    .fill(Rect::new(x + 133, top, right - 10, top + 26), RECESSED);
                ui.draw
                    .fill(Rect::new(x + 133, top, x + 136, top + 26), color);
                ui.draw.text(
                    x + 150,
                    top + 18,
                    format!("{:.1} cm", actor.location[axis]),
                    14,
                    FG,
                );
                ui.button(
                    Rect::new(right - 74, top, right - 42, top + 26),
                    "−",
                    movement(axis, -10),
                    false,
                );
                ui.button(
                    Rect::new(right - 42, top, right - 10, top + 26),
                    "+",
                    movement(axis, 10),
                    false,
                );
            }
            ui.draw.fill(Rect::new(x, y + 278, right, y + 304), HEADER);
            ui.draw.text(x + 10, y + 296, "▾   Rendering", 14, 0xdddddd);
            ui.button(
                Rect::new(x + 10, y + 310, x + 160, y + 337),
                if actor.visible {
                    "☑   Visible"
                } else {
                    "☐   Visible"
                },
                toggle(index),
                false,
            );
        } else {
            ui.draw.text(
                x + 18,
                y + 62,
                "Select an object to view details.",
                14,
                MUTED,
            );
        }
        ui.draw.set_clip(ui.draw.bounds);
    }
}
