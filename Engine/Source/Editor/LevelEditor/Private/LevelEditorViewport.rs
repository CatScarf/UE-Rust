use super::{Action, Canvas, EMaterialTarget, SLevelEditor};
use slate_core::{Point, Rect, font::FSlateFontInfo, style::FStyleColors as Style};

pub struct FAssetDragDropOp {
    id: usize,
    package: String,
    origin: Point,
    dragging: bool,
}

struct FMaterialDrop {
    actors: Vec<usize>,
    target: EMaterialTarget,
    label: String,
}

impl FAssetDragDropOp {
    /// Arm material tiles without activating their asset editor on mouse down.
    pub fn begin(editor: &SLevelEditor, id: usize, origin: Point) -> Option<Self> {
        if editor.menu.is_some() || editor.preview || editor.home.active {
            return None;
        }
        let asset = editor.assets().get(id)?;
        if !SLevelEditor::material_class(&asset.class) {
            return None;
        }
        Some(Self {
            id,
            package: asset.package_name.clone(),
            origin,
            dragging: false,
        })
    }

    /// Latch the drag threshold so returning to the initial point cannot activate the asset.
    pub fn move_to(&mut self, point: Point) -> bool {
        let dx = i64::from(point.x) - i64::from(self.origin.x);
        let dy = i64::from(point.y) - i64::from(self.origin.y);
        self.dragging |= dx.abs() > 4 || dy.abs() > 4 || dx * dx + dy * dy > 16;
        self.dragging
    }

    /// Reject stale content indices after a registry refresh.
    fn valid(&self, editor: &SLevelEditor) -> bool {
        editor.assets().get(self.id).is_some_and(|a| {
            a.package_name == self.package && SLevelEditor::material_class(&a.class)
        })
    }

    /// Restrict viewport drops to unobstructed viewport pixels and the pane under the pointer.
    fn destination(
        editor: &SLevelEditor,
        canvas: &Canvas,
        point: Point,
        all: bool,
    ) -> Option<FMaterialDrop> {
        match canvas.at(point)? {
            Action::PickMaterial(index) => {
                let (actors, slot) = editor.material_selection(index)?;
                let label = editor.world.actors.get(*actors.last()?)?.label.clone();
                Some(FMaterialDrop {
                    actors,
                    target: EMaterialTarget::Matching(slot),
                    label,
                })
            }
            Action::Orbit => {
                let b = canvas.draw.bounds;
                let view = editor
                    .views(b.width(), b.height())
                    .into_iter()
                    .find(|v| v.rect.contains(point))?;
                let (actor, slot) = view.material_hit(&editor.world, point)?;
                let label = editor.world.actors.get(actor)?.label.clone();
                let mut actors = vec![actor];
                if editor.selected == Some(actor) || editor.selection.earlier.contains(&actor) {
                    actors.extend(
                        editor
                            .selection
                            .earlier
                            .iter()
                            .copied()
                            .chain(editor.selected)
                            .filter(|&i| i != actor),
                    )
                }
                let target = if all {
                    EMaterialTarget::All
                } else {
                    EMaterialTarget::Slot(slot)
                };
                Some(FMaterialDrop {
                    actors,
                    target,
                    label,
                })
            }
            _ => None,
        }
    }

    /// Render a non-interactive drag decorator with the actual hovered actor and material slot.
    pub fn paint(&self, editor: &SLevelEditor, canvas: &mut Canvas, point: Point) {
        if !self.dragging || !self.valid(editor) {
            return;
        }
        let bounds = canvas.draw.bounds;
        if !bounds.contains(point) {
            return;
        }
        let Some(asset) = editor.assets().get(self.id) else {
            return;
        };
        let target = Self::destination(editor, canvas, point, false);
        let text = if let Some(drop) = &target {
            let slot = match drop.target {
                EMaterialTarget::Slot(i) | EMaterialTarget::Matching(i) => format!("[{i}]"),
                EMaterialTarget::All => String::new(),
            };
            format!("{} → {} {slot}", asset.name, drop.label)
        } else {
            asset.name.clone()
        };
        let font = FSlateFontInfo::NORMAL;
        let Some((w, h, _)) = canvas.transform.measure(&text, font) else {
            return;
        };
        let size = slate_core::layout::FMargin::symmetric(6, 4);
        let icon = h.max(16);
        let width = (w + icon + size.left * 3).min(bounds.width());
        let height = icon + size.top + size.bottom;
        let x = (point.x + icon).min(bounds.max.x - width).max(bounds.min.x);
        let y = if point.y + icon + height <= bounds.max.y {
            point.y + icon
        } else {
            (point.y - height - icon).max(bounds.min.y)
        };
        let panel = Rect::new(x, y, x + width, y + height);
        let old = canvas.draw.clip;
        canvas.draw.set_clip(panel);
        canvas.draw.rounded(panel, Style::DROPDOWN, 4);
        let mut inner = size.inset(panel);
        let image = Rect::new(inner.min.x, inner.min.y, inner.min.x + icon, inner.max.y);
        if let Some(thumbnail) = &asset.thumbnail {
            slate::SToolTip::thumbnail(canvas, image, thumbnail);
        } else if let Some(brush) = slate_core::app_style::FAppStyle::brush(
            slate_core::app_style::FAppStyle::thumbnail_key(&asset.class),
        ) {
            canvas.draw.elements.push((
                panel,
                slate_core::FSlateDrawElement::Brush(image, brush, 0xffffff),
            ));
        }
        inner.min.x = image.max.x + size.left;
        canvas.label(
            inner,
            &text,
            font,
            if target.is_some() {
                slate::FG
            } else {
                slate::MUTED
            },
        );
        canvas.draw.set_clip(old);
    }

    /// Dispatch a click or commit one drop, leaving aborted drags without a transaction.
    pub fn finish(mut self, editor: &mut SLevelEditor, canvas: &Canvas, point: Point, shift: bool) {
        if !self.valid(editor) {
            return;
        }
        if !self.move_to(point) {
            if canvas.at(point) == Some(Action::Asset(self.id)) {
                editor.execute(Action::Asset(self.id))
            }
            return;
        }
        if let Some(drop) = Self::destination(editor, canvas, point, shift) {
            editor.end_axis();
            editor.error = None;
            editor.change_material(&drop.actors, drop.target, Some(self.id));
            if editor.error.is_none() {
                editor.dismiss_drawers()
            }
        }
    }
}
