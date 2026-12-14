use super::SDetailsView;
use slate::SCanvas;
use slate_core::layout::{FMargin, SHorizontalBox, Slot};
use slate_core::{
    FSlateDrawElement, Rect, app_style::FAppStyle, font::FSlateFontInfo,
    style::FStyleColors as Style,
};

const THUMBNAIL: i32 = 48;
const SHADOW: i32 = 4;
const TOP: i32 = 3;
pub(super) const ROW_HEIGHT: i32 = TOP + THUMBNAIL + SHADOW;

impl<A: Copy> SDetailsView<'_, A> {
    /// Resolve the object's thumbnail and double-click target without opening a package while painting.
    pub(super) fn paint_reference(
        &self,
        ui: &mut SCanvas<A>,
        bounds: Rect,
        top: i32,
        label: &str,
        package: Option<&str>,
        material: Option<(usize, bool)>,
    ) {
        let mut row = Rect::new(bounds.min.x, top, bounds.max.x, top + ROW_HEIGHT);
        let saved = ui.draw.clip;
        let mut clip = row;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        let [name_column, value, _] = Self::columns(row);
        let name_width = (name_column.width() + (value.width() / 8).min(12))
            .min((row.width() - THUMBNAIL - SHADOW).max(0));
        row.min.y += TOP;
        row.max.y -= SHADOW;
        let name = Slot::auto(name_width, THUMBNAIL);
        let mut preview = Slot::auto(THUMBNAIL, THUMBNAIL);
        preview.padding.right = SHADOW + 5;
        let cells = SHorizontalBox::on_arrange_children(row, &[name, preview, Slot::fill(1)]);
        ui.label(
            FMargin::symmetric(6, 0).inset(cells[0]),
            label,
            FSlateFontInfo::SMALL,
            slate::FG,
        );
        let frame = cells[1];
        ui.draw.rounded(frame, Style::RECESSED, 4);
        let index = package.and_then(|path| {
            self.package_indices
                .get(&path.to_ascii_lowercase())
                .copied()
        });
        let asset = index.and_then(|i| self.assets.get(i));
        let title = asset
            .map(|a| a.name.as_str())
            .or_else(|| package.and_then(|p| p.rsplit('/').next()))
            .unwrap_or("None");
        if let Some(path) = package {
            let kind = if material.is_some() {
                "MaterialInterface"
            } else {
                "StaticMesh"
            };
            let key = FAppStyle::thumbnail_key(asset.map_or(kind, |a| &a.class));
            let icon = slate::Icon::Asset(key);
            if let Some(i) = index {
                ui.hit(frame, (self.property_asset)(i));
                ui.icon_highlight(frame, icon, 0xffffff);
            } else {
                ui.captioned_highlight(frame, icon, 0xffffff, path);
            }
            let inner = FMargin::symmetric(1, 1).inset(frame);
            if let Some(image) = asset.and_then(|a| a.thumbnail.as_ref()) {
                slate::SToolTip::thumbnail(ui, inner, image);
            } else if let Some(brush) = FAppStyle::brush(key) {
                ui.draw
                    .elements
                    .push((clip, FSlateDrawElement::Brush(inner, brush, 0xffffff)));
            }
        }
        let font = FSlateFontInfo::SMALL;
        let mut label = cells[2];
        if let Some((slot, overridden)) = material {
            let height = super::view::HEIGHT;
            label.min.y += (label.height() - height) / 2;
            label.max.y = label.min.y + height;
            if overridden && label.width() >= height * 2 {
                let reset = Rect::new(label.max.x - height, label.min.y, label.max.x, label.max.y);
                ui.hit(reset, (self.reset_material)(slot));
                ui.icon_highlight(
                    reset,
                    slate::Icon::Class("PropertyWindow.DiffersFromDefault"),
                    slate::FG,
                );
                label.max.x = reset.min.x;
            }
            if label.width() >= height {
                ui.hit(label, (self.pick_material)(slot));
                ui.draw.rounded(
                    label,
                    if label.contains(ui.pointer) {
                        Style::HOVER
                    } else {
                        Style::RECESSED
                    },
                    4,
                );
                let arrow = Rect::new(label.max.x - height, label.min.y, label.max.x, label.max.y);
                ui.captioned_icon(arrow, slate::Icon::SmallChevron, slate::FG, title);
                label.min.x += SHADOW;
                label.max.x = arrow.min.x;
            }
        }
        if label.width() > 0 {
            let short = ui.transform.middle_ellipsis(label, title, font);
            ui.label(label, short.as_deref().unwrap_or(title), font, slate::FG);
        }
        ui.draw.set_clip(saved);
    }
}
