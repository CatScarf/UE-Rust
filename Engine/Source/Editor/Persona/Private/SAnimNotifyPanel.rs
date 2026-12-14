use slate::SCanvas;
use slate_core::{Rect, app_style::FAppStyle, font::FSlateFontInfo as Font};
use ue_engine::anim_sequence::UAnimSequence;

pub struct SAnimNotifyPanel;

impl SAnimNotifyPanel {
    const KEY: &'static str = "Sequencer.KeyDiamond";

    /// Allocate one row per occupied synchronization track in authored order.
    pub fn height(sequence: &UAnimSequence, available: i32) -> i32 {
        let rows = sequence
            .marker_data
            .markers
            .iter()
            .map(|v| v.track)
            .max()
            .map_or(0, |n| n.saturating_add(1));
        let row = Self::row_height();
        i32::try_from(rows)
            .unwrap_or(i32::MAX)
            .saturating_mul(row)
            .min(available.max(0))
    }

    /// Keep a marker's hit surface large enough for the key and its caption.
    fn row_height() -> i32 {
        let size = FAppStyle::brush(Self::KEY).map_or(0, |brush| brush.size);
        size.max(Font::NORMAL.pixels() as i32) + 4
    }

    /// Draw the current phase and route each visible sync point to an exact time seek.
    pub fn paint<A: Copy>(
        ui: &mut SCanvas<A>,
        rect: Rect,
        sequence: &UAnimSequence,
        phase: f64,
        action: impl Fn(usize) -> A,
    ) {
        if rect.height() <= 0 || rect.width() <= 0 {
            return;
        }
        let row = Self::row_height().min(rect.width());
        let saved = ui.draw.clip;
        let mut clip = rect;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        ui.draw.fill(rect, slate::RECESSED);
        let x = |t: f64| rect.min.x + ((rect.width() - 1) as f64 * t.clamp(0., 1.)).round() as i32;
        let cursor = x(phase);
        ui.draw
            .line(cursor, rect.min.y, cursor, rect.max.y - 1, slate::ACCENT);
        let mut right = vec![rect.max.x; (rect.height() / row + 1) as usize];
        for (i, marker) in sequence.marker_data.markers.iter().enumerate().rev() {
            let Some(limit) = right.get_mut(marker.track) else {
                continue;
            };
            let top = rect.min.y + row * marker.track as i32;
            let center = x(marker.time / sequence.length);
            let left = (center - row / 2).clamp(rect.min.x, rect.max.x - row);
            let key = Rect::new(left, top, left + row, top + row);
            let text = Rect::new(key.max.x, top, *limit, top + row);
            if text.width() > 0 {
                ui.label(text, &marker.name, Font::NORMAL, slate::FG);
            }
            ui.legend_button(key, Self::KEY, action(i), cursor == center, || {
                format!("{}    {:.3} s", marker.name, marker.time)
            });
            *limit = left;
        }
        ui.draw.set_clip(saved);
    }
}
