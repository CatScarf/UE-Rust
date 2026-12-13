use slate_core::FText;
#[path = "ActorHierarchy.rs"]
mod hierarchy;
pub use hierarchy::{FActorHierarchy, Item, Row};
use slate::{FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::{Point, Rect};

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

    /// Draw the visibility control using line segments and a central pupil.
    fn eye<A: Copy>(ui: &mut SCanvas<A>, x: i32, y: i32, visible: bool) {
        let c = if visible { FG } else { MUTED };
        for s in [-1, 1] {
            ui.draw.line(x - 7, y, x - 3, y + s * 4, c);
            ui.draw.line(x - 3, y + s * 4, x + 3, y + s * 4, c);
            ui.draw.line(x + 3, y + s * 4, x + 7, y, c);
        }
        if visible {
            ui.draw.fill(Rect::new(x - 2, y - 2, x + 3, y + 3), c);
        } else {
            ui.draw.line(x - 6, y + 6, x + 6, y - 6, c);
        }
    }

    /// Paint a mesh silhouette with independent top and side faces.
    fn cube<A: Copy>(ui: &mut SCanvas<A>, x: i32, y: i32) {
        let p = |dx, dy| Point {
            x: x + dx,
            y: y + dy,
        };
        let a = p(-7, -3);
        let b = p(7, -3);
        let c = p(0, 0);
        let d = p(0, 8);
        for (q, r, s, t, color) in [
            (a, p(0, -7), b, c, 0xd2d7de),
            (a, c, d, p(-7, 4), 0x939ca5),
            (c, b, p(7, 4), d, 0x636f7d),
        ] {
            ui.draw.triangle([q, r, s], color);
            ui.draw.triangle([q, s, t], color);
        }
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
        let (x, y, right, split) = (r.min.x, r.min.y, r.max.x, r.max.y);
        let column = (r.width() / 4).clamp(54, 125);
        let rows = self.rows();
        let compact = self.world.partition.is_some();
        let row_height = if compact { 21 } else { 23 };
        let start_y = y + if compact { 107 } else { 110 };
        let footer = if compact { 28 } else { 30 };
        let header = if compact { y + 62 } else { y + 64 };
        ui.draw.set_clip(r);
        ui.draw.fill(r, PANEL);
        ui.button(
            Rect::new(x + 5, y + 33, x + 42, y + 58),
            "",
            actions[3],
            self.drawable_only,
        );
        ui.icon(x + 18, y + 42, slate::Icon::Filter, FG);
        ui.draw.text(x + 29, y + 46, "⌄", 12, FG);
        let extra = compact && r.width() > 210;
        if extra {
            ui.icon(right - 42, y + 42, slate::Icon::Folder, MUTED);
            ui.icon(right - 15, y + 42, slate::Icon::Settings, FG);
            ui.hit(Rect::new(right - 27, y + 28, right, y + 55), actions[3]);
        }
        self.search.paint(
            ui,
            Rect::new(x + 48, y + 31, right - if extra { 61 } else { 7 }, y + 54),
            if r.width() < 320 {
                FText::localized("SSceneOutliner", "FilterSearch", "Search...")
            } else {
                "Search Outliner"
            },
            actions[0],
            actions[1],
        );
        ui.draw
            .fill(Rect::new(x, header, right, start_y - row_height), HEADER);
        let pad = if extra { 71 } else { 32 };
        Self::eye(ui, x + 13, header + 11, true);
        if extra {
            ui.draw.text(x + 28, header + 17, "✱", 13, FG);
            ui.draw
                .rounded(Rect::new(x + 55, header + 4, x + 61, header + 12), FG, 3);
            ui.draw.line(x + 58, header + 12, x + 58, header + 18, FG);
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
        let marker = if self.collapsed { "▸" } else { "▾" };
        let root = Rect::new(x + 27, start_y - row_height, right, start_y);
        ui.hit(root, actions[2]);
        if root.contains(ui.pointer) {
            ui.draw.fill(root, 0x363636);
        }
        ui.draw.text(x + pad + 9, start_y - 5, marker, 13, FG);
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
                        Self::cube(ui, icon, mid);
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
                ui.draw.text(
                    icon - 22,
                    mid + 5,
                    if entry.open { "▾" } else { "▸" },
                    13,
                    FG,
                );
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
