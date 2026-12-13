use slate_core::FText;
#[path = "ActorHierarchy.rs"]
mod hierarchy;
pub use hierarchy::{FActorHierarchy, Item, Row};
use slate::{FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::Rect;
use slate_core::layout::{FMargin, SHorizontalBox, SVerticalBox, Slot};

pub struct SSceneOutliner<'a> {
    pub hierarchy: &'a FActorHierarchy,
    pub world: &'a ue_engine::UWorld,
    pub selected: Option<usize>,
    pub scroll: usize,
    pub search: &'a slate::SSearchBox,
    pub collapsed: bool,
    pub drawable_only: bool,
}

impl SSceneOutliner<'_> {
    /// Resolve the type column for a native descriptor or a transient actor.
    fn kind(&self, i: usize) -> &str {
        self.world
            .partition
            .as_ref()
            .map_or("Box", |p| p.actors[i].class.as_str())
    }

    /// Share the hierarchy and filters with keyboard navigation.
    pub fn rows(&self) -> Vec<Row> {
        self.hierarchy
            .rows(self.world, self.search.text(), self.drawable_only)
    }

    /// Choose the style brush matching the actor's visibility state.
    fn eye<A: Copy>(ui: &mut SCanvas<A>, x: i32, y: i32, visible: bool) {
        ui.icon(
            x,
            y,
            if visible {
                slate::Icon::Eye
            } else {
                slate::Icon::Hidden
            },
            if visible { FG } else { MUTED },
        );
    }

    /// Arrange the filter bar and paint visible hierarchy rows inside the dock.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        [select, toggle]: [fn(usize) -> A; 2],
        scroll: fn(i32) -> A,
        actions: [A; 4],
        branch: [fn(Item) -> A; 2],
    ) {
        let (x, right, split) = (r.min.x, r.max.x, r.max.y);
        let column = (r.width() / 4).clamp(54, 125);
        let rows = self.rows();
        let compact = self.world.partition.is_some();
        let row_height = if compact { 21 } else { 23 };
        let footer = if compact { 28 } else { 30 };
        let mut filters = Slot::auto(0, 24);
        filters.padding = FMargin {
            left: 8,
            top: 8,
            right: 8,
            bottom: 4,
        };
        let bands = SVerticalBox::on_arrange_children(
            r,
            &[
                Slot::auto(0, 24),
                filters,
                Slot::auto(0, 24),
                Slot::auto(0, row_height),
                Slot::fill(1),
                Slot::auto(0, footer),
            ],
        );
        let header = bands[2].min.y;
        let start_y = bands[4].min.y;
        ui.draw.set_clip(r);
        ui.draw.fill(r, PANEL);
        let extra = compact && r.width() > 210;
        let mut toggle_slot = Slot::auto(16 + 4 + 6 + 8, 24);
        toggle_slot.padding.right = 2;
        let mut slots = vec![toggle_slot, Slot::fill(1)];
        if extra {
            let mut folder = Slot::auto(24, 24);
            folder.padding.left = 4;
            slots.extend([folder, Slot::auto(24, 24)]);
        }
        let controls = SHorizontalBox::on_arrange_children(bands[1], &slots);
        let mid = bands[1].min.y + bands[1].height() / 2;
        ui.button(controls[0], "", actions[3], self.drawable_only);
        ui.icon(controls[0].min.x + 12, mid, slate::Icon::Filter, FG);
        ui.icon(controls[0].max.x - 7, mid, slate::Icon::SmallChevron, FG);
        if extra {
            ui.icon(controls[2].min.x + 12, mid, slate::Icon::NewFolder, MUTED);
            ui.icon(controls[3].min.x + 12, mid, slate::Icon::Settings, FG);
            ui.hit(controls[3], actions[3]);
        }
        self.search.paint(
            ui,
            controls[1],
            FText::localized("SSceneOutliner", "FilterSearch", "Search..."),
            actions[0],
            actions[1],
        );
        ui.draw
            .fill(Rect::new(x, header, right, start_y - row_height), HEADER);
        let pad = if extra { 71 } else { 32 };
        Self::eye(ui, x + 13, header + 11, true);
        if extra {
            ui.icon(x + 36, header + 12, slate::Icon::Modified, FG);
            ui.icon(x + 58, header + 12, slate::Icon::Pinned, FG);
            for offset in [24, 47] {
                ui.draw.fill(
                    Rect::new(x + offset, header, x + offset + 1, header + 23),
                    0x181818,
                );
            }
        }
        ui.draw.text(
            x + pad + 5,
            header + 16,
            FText::localized(
                "SceneOutlinerPublicTypes",
                "ItemLabelColumnName",
                "Item Label",
            ),
            13,
            FG,
        );
        ui.draw.text(
            right - column + 8,
            header + 16,
            FText::localized("SceneOutlinerPublicTypes", "TypeColumnName", "Type"),
            13,
            FG,
        );
        for sx in [x + pad, right - column] {
            ui.draw
                .fill(Rect::new(sx, header + 2, sx + 1, header + 20), 0x414141);
        }
        let title = self.world.map_name.as_deref().unwrap_or("Untitled");
        let root = Rect::new(x + 27, start_y - row_height, right, start_y);
        ui.hit(root, actions[2]);
        if root.contains(ui.pointer) {
            ui.draw.fill(root, 0x363636);
        }
        ui.icon(
            x + pad + 15,
            start_y - row_height / 2,
            slate::Icon::TreeArrow(!self.collapsed),
            FG,
        );
        ui.icon(x + pad + 31, start_y - row_height / 2, slate::Icon::Map, FG);
        ui.draw
            .set_clip(Rect::new(x, start_y - row_height, right - column, start_y));
        ui.draw.text(
            x + pad + 44,
            start_y - 5,
            format!(
                "{title} {}",
                FText::localized("SceneOutliner_WorldTreeItem", "EditorPostfix", "(Editor)")
            ),
            13,
            FG,
        );
        ui.draw.set_clip(r);
        if extra {
            ui.draw.text(
                right - column + 8,
                start_y - 5,
                FText::localized("SceneOutlinerActorInfoColumn", "WorldTypeName", "World"),
                13,
                MUTED,
            );
        }
        let capacity = ((split - footer - start_y) / row_height).max(0) as usize;
        let start = self.scroll.min(rows.len().saturating_sub(capacity));
        let clip = Rect::new(x, start_y, right, split - footer);
        ui.draw.set_clip(clip);
        for (row, entry) in rows
            .iter()
            .skip(start)
            .take(if self.collapsed { 0 } else { capacity })
            .enumerate()
        {
            let top = start_y + row as i32 * row_height;
            let mid = top + row_height / 2;
            let bottom = top + row_height;
            let body = Rect::new(x, top, right, bottom);
            let selected = matches!(entry.item,Item::Actor(i) if Some(i)==self.selected);
            if selected || body.contains(ui.pointer) {
                ui.draw
                    .fill(body, if selected { slate::ACCENT } else { 0x393939 });
            }
            let indent = x + if compact { pad + 42 } else { 58 } + entry.depth.min(12) * 14;
            let icon = indent.min(right - column - 22).max(x + 49);
            let (label, kind, visibility) = match entry.item {
                Item::Actor(i) => {
                    let actor = &self.world.actors[i];
                    ui.hit(body, select(i));
                    let kind = self.kind(i);
                    if matches!(kind, "StaticMeshActor" | "Box") {
                        ui.icon(icon, mid, slate::Icon::Box, FG);
                    } else if kind.ends_with("Light") {
                        ui.icon(icon, mid, slate::Icon::Light, 0xf3c655);
                    } else {
                        ui.draw.text(icon - 6, mid + 5, "◆", 12, 0x76a4cc);
                    }
                    (
                        actor.label.as_str(),
                        kind,
                        self.world.visibility(i).map(|v| (v, toggle(i))),
                    )
                }
                Item::Folder(guid) => {
                    let Some(folder) = self
                        .world
                        .partition
                        .as_ref()
                        .and_then(|p| p.folders.get(&guid))
                    else {
                        continue;
                    };
                    ui.hit(body, branch[0](entry.item));
                    ui.icon(
                        icon,
                        mid,
                        slate::Icon::Folder,
                        if entry.open { 0xdca95a } else { 0xb98945 },
                    );
                    let mut actors = self
                        .hierarchy
                        .descendants(entry.item)
                        .into_iter()
                        .filter_map(|i| self.world.visibility(i))
                        .peekable();
                    let visible = actors
                        .peek()
                        .is_some()
                        .then(|| (actors.any(|v| v), branch[1](entry.item)));
                    (
                        folder.label.as_str(),
                        FText::localized(
                            "SceneOutlinerActorInfoColumn",
                            "FolderTypeName",
                            "Folder",
                        ),
                        visible,
                    )
                }
            };
            if let Some((shown, action)) = visibility {
                ui.hit(Rect::new(x, top, x + 32, bottom), action);
                if !compact || !shown || body.contains(ui.pointer) {
                    Self::eye(ui, x + 13, mid, shown);
                }
            }
            if entry.branch {
                ui.hit(
                    Rect::new(icon - 26, top, icon - 8, bottom),
                    branch[0](entry.item),
                );
                ui.icon(icon - 16, mid, slate::Icon::TreeArrow(entry.open), FG);
            }
            ui.draw
                .set_clip(Rect::new(icon + 10, top, right - column, bottom));
            ui.draw.text(
                icon + 12,
                mid + 5,
                label,
                13,
                if selected { 0xffffff } else { FG },
            );
            ui.draw
                .set_clip(Rect::new(right - column + 1, top, right, bottom));
            ui.draw.text(
                right - column + 8,
                mid + 5,
                kind,
                13,
                if selected { 0xffffff } else { MUTED },
            );
            ui.draw.set_clip(clip);
        }
        ui.draw.set_clip(r);
        let total = self.world.actors.len();
        let ns = "SceneOutliner_ActorBrowsingMode";
        let caption = if self.search.text().is_empty() && !self.drawable_only {
            if self.selected.is_some() {
                FText::localized(
                    ns,
                    "ShowingAllActorsSelectedFmt",
                    "{0} actors ({1} selected)",
                )
                .replace("{0}", &total.to_string())
                .replace("{1}", "1")
            } else if let Some(partition) = &self.world.partition {
                FText::localized(ns, "ShowingAllLoadedActorsFmt", "{0} actors ({1} loaded)")
                    .replace("{0}", &total.to_string())
                    .replace("{1}", &partition.transforms.len().to_string())
            } else {
                FText::localized(ns, "ShowingAllActorsFmt", "{0} actors")
                    .replace("{0}", &total.to_string())
            }
        } else {
            let shown = rows
                .iter()
                .filter(|row| matches!(row.item, Item::Actor(_)))
                .count();
            FText::localized(ns, "ShowingOnlySomeActorsFmt", "Showing {0} of {1} actors")
                .replace("{0}", &shown.to_string())
                .replace("{1}", &total.to_string())
        };
        if compact {
            ui.draw
                .fill(Rect::new(x, split - footer, right, split), HEADER);
            if rows.len() > capacity && capacity > 0 {
                let track = (split - footer - start_y).max(1);
                let thumb = (track * capacity as i32 / rows.len() as i32)
                    .max(5)
                    .min(track);
                let at = start_y + (track - thumb) * start as i32 / (rows.len() - capacity) as i32;
                ui.draw.rounded(
                    Rect::new(right - 10, at, right - 3, at + thumb),
                    0x515151,
                    4,
                );
            }
            ui.draw.text(x + 14, split - 11, caption, 13, FG);
            ui.draw.set_clip(ui.draw.bounds);
            return;
        }
        ui.draw.text(x + 10, split - 8, caption, 13, MUTED);
        ui.button(
            Rect::new(right - 62, split - footer, right - 33, split - 1),
            "▲",
            scroll(-1),
            false,
        );
        ui.button(
            Rect::new(right - 32, split - footer, right, split - 1),
            "▼",
            scroll(1),
            false,
        );
        ui.draw.set_clip(ui.draw.bounds);
    }
}
