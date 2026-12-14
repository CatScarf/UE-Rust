use slate::{FG, PANEL, SCanvas};
use slate_core::font::FSlateFontInfo;
use slate_core::layout::{Align, FMargin, SHorizontalBox, SVerticalBox, Slot};
use slate_core::{FText, Rect, style::FStyleColors};

pub(super) struct SDetailNameArea;

impl SDetailNameArea {
    /// Combine the icon, SimpleButton padding and its content margin.
    fn lock_content() -> Slot {
        let mut image = Slot::auto(16, 16);
        image.padding = FMargin::symmetric(2 + 4, 1 + 2);
        image
    }

    /// Allocate a fixed name row above the scrolling property tree.
    pub(super) fn bounds(content: Rect, padding: FMargin) -> Rect {
        let size = Self::lock_content().compute_desired_size();
        let mut row = Slot::auto(size.x, size.y);
        row.padding = padding;
        let mut area = SVerticalBox::on_arrange_children(content, &[row])[0];
        area.clip(content);
        area
    }

    /// Keep the pin button reachable when a long actor label is clipped.
    pub(super) fn actor<A: Copy>(
        ui: &mut SCanvas<A>,
        area: Rect,
        kind: &str,
        title: &str,
        (edit, rename): (Option<&slate::SInlineEditableTextBlock>, A),
        (action, locked): (A, bool),
    ) {
        let image = Self::lock_content();
        let size = image.compute_desired_size();
        let mut button = Slot::auto(size.x, size.y);
        button.vertical = Align::Center;
        button.padding = FMargin::symmetric(4, 0);
        let mut label = Slot::fill(1);
        label.padding = FMargin {
            left: 8,
            right: 3,
            ..Default::default()
        };
        let key = slate_core::app_style::FAppStyle::actor_icon_key(kind);
        let brush = slate_core::app_style::FAppStyle::brush(key);
        let extent = brush.as_ref().map_or(0, |b| b.size);
        let mut class_icon = Slot::auto(extent, extent);
        class_icon.vertical = Align::Center;
        let cells = SHorizontalBox::on_arrange_children(area, &[class_icon, label, button]);
        if let Some(brush) = brush {
            let tint = ui.icon_highlight(cells[0], slate::Icon::Class(key), FG);
            ui.draw.elements.push((
                ui.draw.clip,
                slate_core::FSlateDrawElement::Brush(cells[0], brush, tint),
            ));
        }
        let font = FSlateFontInfo {
            points: 11,
            ..FSlateFontInfo::NORMAL
        };
        edit.unwrap_or(&Default::default())
            .paint(ui, cells[1], title, font, rename);
        let mut hit = cells[2];
        hit.clip(area);
        if hit.width() < size.x || hit.height() < size.y {
            return;
        }
        ui.hit(hit, action);
        let tint = ui.icon_highlight(hit, slate::Icon::PropertyLock(locked), FG);
        let icon = image.arrange(hit);
        ui.icon(
            icon.min.x + icon.width() / 2,
            icon.min.y + icon.height() / 2,
            slate::Icon::PropertyLock(locked),
            tint,
        );
    }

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
