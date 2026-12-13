use slate::{FG, PANEL, SCanvas};
use slate_core::font::FSlateFontInfo;
use slate_core::layout::{Align, FMargin, SHorizontalBox, SVerticalBox, Slot};
use slate_core::{FText, Rect, style::FStyleColors};

pub(super) struct SDetailNameArea;

impl SDetailNameArea {
    /// Measure the empty selection row within the owning editor's name area slot.
    pub(super) fn selection_tip<A: Copy>(ui: &mut SCanvas<A>, bounds: Rect, padding: FMargin) {
        let tip = FText::localized(
            "SDetailsView",
            "NoObjectsSelected",
            "Select an object to view details.",
        );
        let font = FSlateFontInfo::HINT;
        let (width, height, _) = ui.transform.measure(tip, font).unwrap_or_default();
        let mut text = Slot::fill(1);
        text.horizontal = Align::Center;
        text.desired = slate_core::Point {
            x: width,
            y: height,
        };
        text.padding = FMargin {
            left: 2,
            top: 24,
            right: 2,
            bottom: 2,
        };
        let size = SHorizontalBox::compute_desired_size(&[text]);
        let mut area = Slot::auto(size.x, size.y);
        area.padding = padding;
        let rows = SVerticalBox::on_arrange_children(bounds, &[area]);
        let cells = SHorizontalBox::on_arrange_children(rows[0], &[text]);
        ui.label(cells[0], tip, font, FStyleColors::blend(FG, PANEL, 0.6));
    }
}
