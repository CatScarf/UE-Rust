use super::{image::UImage, text_block::UTextBlock, widget::FWidgetProperties};
use core_uobject::package::FPackage;
use slate::constraint_canvas::{FSlot, SConstraintCanvas};
use slate_core::{FSlateWindowElementList, Rect};
use std::{collections::BTreeMap, path::Path};

enum UWidget {
    Image(UImage),
    Text(i32, UTextBlock),
    Panel(UCanvasPanel),
}

struct UCanvasPanelSlot {
    slot: FSlot,
    content: UWidget,
}

pub(super) struct UCanvasPanel {
    slots: Vec<UCanvasPanelSlot>,
}

impl UCanvasPanelSlot {
    /// Resolve offsets, anchors, pivot and sorting attributes on an exported slot.
    fn layout(properties: &FWidgetProperties<'_>) -> Result<FSlot, String> {
        let mut slot = FSlot::default();
        let data = properties
            .nested("LayoutData")
            .map_err(|e| format!("Anchor data: {e}"))?;
        let margin = data
            .nested("Offsets")
            .map_err(|e| format!("Slot offsets: {e}"))?;
        for (i, key) in ["Left", "Top", "Right", "Bottom"].into_iter().enumerate() {
            slot.layout.offsets[i] = margin
                .floats(key, [slot.layout.offsets[i]])
                .map_err(|e| format!("Margin {key}: {e}"))?[0];
        }
        let anchors = data
            .nested("Anchors")
            .map_err(|e| format!("Panel anchors: {e}"))?;
        slot.layout.anchors.minimum = anchors
            .vector("Minimum", [0.; 2])
            .map_err(|e| format!("Minimum: {e}"))?;
        slot.layout.anchors.maximum = anchors
            .vector("Maximum", [0.; 2])
            .map_err(|e| format!("Maximum: {e}"))?;
        slot.layout.alignment = data
            .vector("Alignment", [0.; 2])
            .map_err(|e| format!("Alignment: {e}"))?;
        slot.auto_size = properties
            .field("bAutoSize")
            .is_some_and(|t| t.flags & 16 != 0);
        slot.z_order = properties
            .int("ZOrder", 0)
            .map_err(|e| format!("Paint order: {e}"))?;
        Ok(slot)
    }

    /// Arrange visible descendants with their current desired sizes.
    fn paint(
        &self,
        canvas: &SConstraintCanvas,
        values: &BTreeMap<i32, String>,
        list: &mut FSlateWindowElementList,
    ) -> Result<(), String> {
        match &self.content {
            UWidget::Image(image) => {
                let bounds = canvas.arrange(&self.slot, image.desired.map(|n| n * canvas.scale));
                list.image(bounds, image.brush.clone());
            }
            UWidget::Text(id, block) => {
                let value = values
                    .get(id)
                    .ok_or_else(|| format!("Missing text slot {id}"))?;
                if !value.is_empty() {
                    let layout = block
                        .layout(value, canvas.scale)
                        .map_err(|e| format!("Text layout {id}: {e}"))?;
                    let rect = canvas.arrange(&self.slot, layout.desired);
                    layout.paint(list, rect);
                }
            }
            UWidget::Panel(panel) => {
                let bounds = canvas.arrange(&self.slot, [0.; 2]);
                panel
                    .paint(bounds, canvas.scale, values, list)
                    .map_err(|e| format!("Nested canvas: {e}"))?;
            }
        }
        Ok(())
    }
}

impl UCanvasPanel {
    /// Follow the generated tree's root reference and ignore designer-only exports.
    pub fn read(
        content: &Path,
        package: &FPackage,
        bytes: &[u8],
        tree: i32,
    ) -> Result<Self, String> {
        let fields = FWidgetProperties::read(package, bytes, tree)
            .map_err(|e| format!("Read widget tree: {e}"))?;
        let root = fields
            .int("RootWidget", 0)
            .map_err(|e| format!("Widget root: {e}"))?;
        let mut visited = std::collections::BTreeSet::new();
        Self::load(content, package, bytes, root, &mut visited, 0)
            .map_err(|e| format!("Root panel {root}: {e}"))
    }

    /// Build the authored child hierarchy and preserve sibling order within each Z layer.
    fn load(
        content: &Path,
        package: &FPackage,
        bytes: &[u8],
        root: i32,
        visited: &mut std::collections::BTreeSet<i32>,
        depth: usize,
    ) -> Result<Self, String> {
        if depth >= 64 || !visited.insert(root) {
            return Err(format!("Invalid widget nesting at {root}"));
        }
        let fields = FWidgetProperties::read(package, bytes, root)
            .map_err(|e| format!("Panel {root}: {e}"))?;
        let mut slots = Vec::new();
        if !fields
            .visible()
            .map_err(|e| format!("Panel visibility: {e}"))?
        {
            return Ok(Self { slots });
        }
        for id in fields.slots().map_err(|e| format!("Panel children: {e}"))? {
            let props = FWidgetProperties::read(package, bytes, id)
                .map_err(|e| format!("Panel slot {id}: {e}"))?;
            let slot = UCanvasPanelSlot::layout(&props).map_err(|e| format!("Slot {id}: {e}"))?;
            let item = props
                .int("Content", 0)
                .map_err(|e| format!("Slot {id} content: {e}"))?;
            if props
                .int("Parent", 0)
                .map_err(|e| format!("Slot {id} parent: {e}"))?
                != root
            {
                return Err(format!("Unrelated slot {id} in {root}"));
            }
            let child = FWidgetProperties::read(package, bytes, item)
                .map_err(|e| format!("Slot child {item}: {e}"))?;
            if !child
                .visible()
                .map_err(|e| format!("Visibility {item}: {e}"))?
            {
                continue;
            }
            let export = &package.exports[(item - 1) as usize];
            let kind = package
                .object(export.class)
                .map_err(|e| format!("Widget type {item}: {e}"))?;
            let widget = match kind {
                "Image" => UWidget::Image(
                    UImage::read(content, package, &child)
                        .map_err(|e| format!("Image {}: {e}", export.name))?,
                ),
                "TextBlock" => UWidget::Text(
                    item,
                    UTextBlock::read(&child).map_err(|e| format!("Text {}: {e}", export.name))?,
                ),
                "CanvasPanel" => UWidget::Panel(
                    Self::load(content, package, bytes, item, visited, depth + 1)
                        .map_err(|e| format!("Panel {item}: {e}"))?,
                ),
                _ => return Err(format!("Unsupported panel widget {kind}")),
            };
            slots.push(UCanvasPanelSlot {
                slot,
                content: widget,
            });
        }
        slots.sort_by_key(|s| s.slot.z_order);
        Ok(Self { slots })
    }

    /// Build Slate elements for a physical game viewport without applying editor DPI twice.
    pub fn paint(
        &self,
        bounds: Rect,
        scale: f32,
        values: &BTreeMap<i32, String>,
        list: &mut FSlateWindowElementList,
    ) -> Result<(), String> {
        let canvas = SConstraintCanvas { bounds, scale };
        for child in &self.slots {
            child
                .paint(&canvas, values, list)
                .map_err(|e| format!("Canvas child: {e}"))?;
        }
        Ok(())
    }
}
