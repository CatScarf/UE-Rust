use crate::{FG, SCanvas};
use slate_core::layout::{Align, FMargin, SHorizontalBox, Slot};
use slate_core::style_set::FSlateVectorImageBrush;
use slate_core::{FSlateDrawElement, Rect, app_style::FAppStyle};

pub struct SComboButton {
    icon: Option<crate::Icon>,
    images: [Option<FSlateVectorImageBrush>; 2],
    padding: FMargin,
}

impl SComboButton {
    /// Compose SimpleComboButtonWithIcon from the normal button margin and content override.
    pub fn simple_icon(key: &str, arrow: bool, content: FMargin) -> Self {
        Self {
            icon: match key {
                "Icons.Filter" => Some(crate::Icon::Filter),
                "Icons.Settings" => Some(crate::Icon::Settings),
                "SceneOutliner.NewFolderIcon" => Some(crate::Icon::NewFolder),
                _ => None,
            },
            images: [
                FAppStyle::brush(key),
                if arrow {
                    FAppStyle::brush("SimpleComboButton.DownArrow")
                } else {
                    None
                },
            ],
            padding: FMargin {
                left: 2 + content.left,
                right: 2 + content.right,
                top: 1 + content.top,
                bottom: 1 + content.bottom,
            },
        }
    }

    /// Apply the combo arrow margin only when its image is present.
    fn children(&self) -> [Slot; 2] {
        std::array::from_fn(|i| {
            let extent = self.images[i].map_or(0, |brush| brush.size);
            let mut child = Slot::auto(extent, extent);
            child.vertical = Align::Center;
            if i == 1 && extent > 0 {
                child.padding = FMargin::symmetric(2, 2);
            }
            child
        })
    }

    /// Measure image and arrow before allocating the button's toolbar slot.
    pub fn slot(&self) -> Slot {
        let size = SHorizontalBox::compute_desired_size(&self.children());
        let mut child = Slot::auto(size.x, size.y);
        child.padding = self.padding;
        let size = child.compute_desired_size();
        let mut slot = Slot::auto(size.x, size.y);
        slot.vertical = Align::Center;
        slot
    }

    /// Paint image children using the same arrangement as the button hit region.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        bounds: Rect,
        action: Option<A>,
        selected: bool,
    ) {
        if let Some(action) = action {
            ui.button(bounds, "", action, selected);
        }
        let color = if action.is_some() && (bounds.contains(ui.pointer) || selected) {
            0xffffff
        } else {
            FG
        };
        if let Some(icon) = self.icon {
            ui.hover_icon(bounds, icon, color);
        }
        let inner = self.padding.inset(bounds);
        let cells = SHorizontalBox::on_arrange_children(inner, &self.children());
        for (image, cell) in self.images.iter().zip(cells) {
            if let Some(brush) = image {
                let start = ui.draw.elements.len();
                ui.draw
                    .elements
                    .push((ui.draw.clip, FSlateDrawElement::Brush(cell, *brush, color)));
                let delta = (inner.min.y + inner.max.y - cell.min.y - cell.max.y) as f32 * 0.5;
                ui.draw.position_elements(start, [0., delta]);
            }
        }
    }
}
