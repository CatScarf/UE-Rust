use slate::{FG, PANEL, SCanvas};
use slate_core::font::FSlateFontInfo;
use slate_core::layout::{Align, FMargin, SHorizontalBox, SVerticalBox, Slot};
use slate_core::{FText, Rect, style::FStyleColors};

impl<A: Copy> super::SDetailsView<'_, A> {
    /// Arrange the selected actor and its serialized static mesh root with the same class brushes as the Outliner.
    pub(super) fn component_tree(
        &self,
        ui: &mut SCanvas<A>,
        area: Rect,
        class: &str,
        actor: &str,
        component: &str,
    ) {
        let (expanded, action) = self.tree;
        let height = if expanded {
            area.height() / 2
        } else {
            area.height()
        };
        let row = Rect::new(area.min.x, area.min.y, area.max.x, area.min.y + height);
        ui.draw.rounded(row, FStyleColors::SELECT, 4);
        let arrow = slate::SExpanderArrow {
            depth: 0,
            indent: 0,
        }
        .slot();
        let mut image = Slot::auto(16, 16);
        image.vertical = Align::Center;
        image.padding.right = 4;
        let slots = [arrow, image, Slot::fill(1)];
        let cells = SHorizontalBox::on_arrange_children(row, &slots);
        let (button, icon, label) = (cells[0], cells[1], cells[2]);
        slate::SExpanderArrow::paint(ui, button, expanded, true, action, actor);
        let key = slate_core::app_style::FAppStyle::actor_icon_key(class);
        ui.captioned_icon(icon, slate::Icon::Class(key), FG, actor);
        ui.label(label, actor, FSlateFontInfo::NORMAL, FG);
        if expanded {
            let child = Rect::new(icon.min.x, row.max.y, area.max.x, area.max.y);
            let children = SHorizontalBox::on_arrange_children(child, &slots);
            let (icon, label) = (children[1], children[2]);
            ui.captioned_icon(
                icon,
                slate::Icon::Class("ClassIcon.StaticMeshComponent"),
                FG,
                component,
            );
            ui.label(label, component, FSlateFontInfo::SMALL, FG);
        }
    }

    /// Bind the three localized mobility choices to the inspected root.
    pub(super) fn mobility_row(
        &self,
        ui: &mut SCanvas<A>,
        row: Rect,
        current: ue_engine::scene_component::EComponentMobility,
    ) {
        use ue_engine::scene_component::EComponentMobility as Mobility;
        let mut visible = row;
        visible.clip(ui.draw.clip);
        if visible.height() <= 0 || visible.width() <= 0 {
            return;
        }
        let thirds = Slot::fill(1);
        let cells =
            SHorizontalBox::on_arrange_children(row, &[Slot::fill(3), thirds, thirds, thirds]);
        ui.label(
            FMargin::symmetric(6, 0).inset(cells[0]),
            super::Category::WorldTransform.label(3),
            FSlateFontInfo::SMALL,
            FG,
        );
        for (cell, (value, name)) in cells[1..].iter().zip([
            (Mobility::Static, "Static"),
            (Mobility::Stationary, "Stationary"),
            (Mobility::Movable, "Movable"),
        ]) {
            let label = FText::by_key("MobilityCustomization", name, name);
            let active = current == value;
            let bounds = FMargin::symmetric(1, 1).inset(*cell);
            ui.hit(bounds, (self.mobility)(value));
            ui.draw.rounded(
                bounds,
                if active {
                    FStyleColors::PRIMARY
                } else if bounds.contains(ui.pointer) {
                    FStyleColors::HOVER
                } else {
                    FStyleColors::INPUT
                },
                3,
            );
            let font = FSlateFontInfo::SMALL;
            let width = ui
                .transform
                .measure(label, font)
                .map_or(bounds.width(), |m| m.0);
            let mut text = bounds;
            text.min.x += ((bounds.width() - width) / 2).max(0);
            ui.label(text, label, font, FG);
        }
    }
}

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
