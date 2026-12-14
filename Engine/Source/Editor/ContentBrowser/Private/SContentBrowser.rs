#[path = "SAssetView.rs"]
mod asset;
#[path = "HistoryManager.rs"]
mod history;
#[path = "SPathView.rs"]
mod path;
#[path = "AssetViewWidgets.rs"]
mod widgets;
pub use asset::{FAssetView, FAssetViewItem, SAssetView};
pub use path::{PathAction, SPathView};
use slate::{ACCENT, FG, HEADER, MUTED, SCanvas};
use slate_core::{Point, Rect};
pub struct BrowserCommands<A> {
    pub select: fn(usize) -> A,
    pub folder: fn(usize) -> A,
    pub scroll: A,
    pub shapes: fn(bool) -> A,
    pub search: [A; 2],
    pub navigate: fn(PathAction) -> A,
    pub dock: Option<A>,
}

pub enum BrowserWheel {
    Tree(PathAction),
    Scroll(i32),
}
pub struct SContentBrowser {
    pub bounds: Rect,
    pub view: SAssetView,
}
impl SContentBrowser {
    /// Show the built-in shape palette and instantiate assets on click.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, spawn: fn(usize) -> A, add: A) {
        let r = self.bounds;
        let left = r.min.x - 5;
        let y = r.min.y;
        ui.draw.set_clip(r);
        ui.draw.fill(r, slate::PANEL);

        ui.button(
            Rect::new(left + 14, y + 10, left + 96, y + 35),
            "+   Add",
            add,
            false,
        );
        ui.draw
            .text(left + 120, y + 28, "Content    /    Basic Shapes", 14, FG);
        ui.draw.fill(
            Rect::new(left + 10, y + 42, left + 216, r.max.y - 4),
            slate::RECESSED,
        );
        ui.icon(left + 25, y + 59, slate::Icon::Folder, FG);
        ui.draw.text(left + 43, y + 64, "Content", 14, FG);
        ui.draw
            .fill(Rect::new(left + 11, y + 73, left + 215, y + 96), ACCENT);
        ui.draw
            .text(left + 43, y + 90, "Basic Shapes", 14, 0xffffff);
        for (i, name) in ["Cube", "Column", "Platform"].into_iter().enumerate() {
            let x = left + 233 + i as i32 * 121;
            let top = y + 43;
            let tile = Rect::new(x, top, x + 111, (top + 135).min(r.max.y - 2));
            ui.hit(tile, spawn(i));
            ui.draw.fill(
                tile,
                if tile.contains(ui.pointer) {
                    ACCENT
                } else {
                    HEADER
                },
            );
            let h = (tile.height() - 29).max(4);
            ui.draw
                .fill(Rect::new(x + 3, top + 3, x + 108, top + h), slate::RECESSED);
            Self::icon(
                ui,
                x + 55,
                top + h / 2,
                [26, 15, 35][i].min(h / 3),
                [31, 52, 11][i].min(h / 2),
            );
            ui.draw
                .fill(Rect::new(x + 3, top + h, x + 108, top + h + 2), 0x4ec4bd);
            ui.draw.text(x + 8, top + h + 20, name, 14, FG);
        }
        if r.height() > 205 {
            ui.draw.text(left + 235, r.max.y - 11, "3 items", 13, MUTED);
        }
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Draw the three visible faces of a primitive thumbnail.
    fn icon<A: Copy>(ui: &mut SCanvas<A>, x: i32, y: i32, w: i32, h: i32) {
        let a = Point {
            x: x - w,
            y: y - h / 2,
        };
        let b = Point { x, y: a.y - w / 2 };
        let c = Point { x: x + w, y: a.y };
        let d = Point { x, y: a.y + w / 2 };
        let down = |p: Point| Point { x: p.x, y: p.y + h };
        for (p, q, s, t, color) in [
            (a, b, c, d, 0xe2e4e7),
            (a, d, down(d), down(a), 0xadb5bd),
            (d, c, down(c), down(d), 0x707982),
        ] {
            ui.draw.triangle([p, q, s], color);
            ui.draw.triangle([p, s, t], color);
        }
    }
}

impl SContentBrowser {
    /// Apply Slate wheel units to the visible grid independently of the source tree.
    pub fn wheel(&self, p: Point, bar: slate::SScrollBar, delta: i32) -> BrowserWheel {
        if p.x < self.bounds.min.x + 215 {
            return BrowserWheel::Tree(PathAction::Scroll(
                delta,
                ((self.bounds.height() - 124) / 23).max(1) as usize,
            ));
        }
        let step = (delta as f32 * slate::SScrollBar::WHEEL_STEP).round() as i32;
        BrowserWheel::Scroll(bar.offset.saturating_add(step).clamp(0, bar.range))
    }

    /// Exclude the path tree, toolbar and asset count from the tile viewport.
    pub fn asset_area(&self) -> Rect {
        let mut r = self.bounds;
        r.min.x += 225;
        r.min.y += 43;
        r.max.y -= 26;
        r
    }

    /// Reserve the vertical track before measuring the number of tiles per line.
    pub fn columns(&self) -> usize {
        ((self.asset_area().width() - slate::SScrollBar::SLOT_WIDTH) / self.view.stride().0).max(1)
            as usize
    }

    /// Reveal a synchronized item with the smallest movement that exposes its full row.
    pub fn scrollbar(
        &self,
        filtered: &[FAssetViewItem],
        synced: Option<usize>,
        offset: i32,
    ) -> slate::SScrollBar {
        let area = self.asset_area();
        let columns = self.columns();
        let height = self.view.stride().1;
        let extent = (filtered.len().div_ceil(columns) as i32).saturating_mul(height);
        let requested = synced
            .and_then(|id| {
                filtered
                    .iter()
                    .position(|&i| i == FAssetViewItem::Asset(id))
            })
            .map_or(offset, |index| {
                let top = (index / columns) as i32 * height;
                offset.clamp(top - (area.height() - height).max(0), top)
            });
        slate::SScrollBar::vertical(area, extent, requested)
    }

    /// Reserve the measured dock command at the trailing edge of the drawer toolbar.
    fn drawer_dock_button<A: Copy>(ui: &mut SCanvas<A>, r: Rect, dock: Option<A>) -> i32 {
        let Some(action) = dock else { return r.max.x };
        let title = slate_core::FText::by_key("ContentBrowser", "DockInLayout", "Dock in Layout");
        let font = slate_core::font::FSlateFontInfo::NORMAL;
        let label = ui.transform.measure(title, font).map_or(0, |m| m.0);
        let width = 16 + 2 * 4 + label + 2 * 4;
        let left = r.max.x - width;
        if left < r.min.x + 164 {
            return r.max.x;
        }
        let bounds = Rect::new(left, r.min.y + 9, r.max.x, r.min.y + 35);
        ui.tool(bounds, slate::Icon::Layout, title, action, false, false);
        left
    }

    /// Arrange the visible tile rows and share the path controls with the shape palette.
    pub fn project<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        view: FAssetView<'_>,
        commands: BrowserCommands<A>,
    ) {
        let BrowserCommands {
            select,
            folder,
            scroll,
            shapes,
            search,
            navigate,
            dock,
        } = commands;
        let r = self.bounds;
        let left = r.min.x - 5;
        let y = r.min.y;
        ui.draw.set_clip(r);
        if !view.shapes {
            if dock.is_none() {
                ui.draw.fill(r, slate::PANEL);
            }

            ui.draw.fill(
                Rect::new(left + 10, y + 42, left + 216, r.max.y - 4),
                slate::RECESSED,
            );

            let cols = self.columns();
            let (width, height) = self.view.stride();
            let end = Self::drawer_dock_button(ui, r, dock);
            let bar = self.scrollbar(view.filtered, view.synced, view.offset);
            let start = (bar.offset / height) as usize * cols;
            let inset = bar.offset % height;
            let rows = (bar.track.height().max(0) + inset + height - 1) / height;
            let stop = (start + rows as usize * cols).min(view.filtered.len());
            let field = (end - 510).max(left + 12);
            if field > left + 110 {
                view.paths
                    .trail(ui, Rect::new(left + 12, y + 9, field - 5, y + 35), navigate);
            }
            let box_left = if field > left + 110 { field } else { left + 12 };
            view.search.paint(
                ui,
                Rect::new(box_left, y + 9, end - 8, y + 35),
                &view.paths.asset_hint(),
                search[0],
                search[1],
            );
            let mut viewport = self.asset_area();
            viewport.max.x = bar.track.min.x;
            viewport.clip(r);
            ui.draw.set_clip(viewport);
            if view.filtered.is_empty() {
                ui.draw.text(left + 234, y + 69, "No matches", 14, MUTED);
            }
            for (n, &item) in view.filtered[start.min(stop)..stop].iter().enumerate() {
                let x = left + 232 + (n % cols) as i32 * width;
                let top = viewport.min.y - inset + (n / cols) as i32 * height;
                let dimension = self.view.dimension();
                let tile = Rect::new(
                    x,
                    top,
                    x + dimension,
                    top + dimension + self.view.label_height(),
                );
                let active = view.selected == Some(item);
                match item {
                    FAssetViewItem::Asset(i) => widgets::SAssetTileItem {
                        tile,
                        view: self.view,
                        asset: &view.assets[i],
                        active,
                    }
                    .paint(ui, select(i)),
                    FAssetViewItem::Folder(i) => {
                        if let Some((name, _)) = view.paths.destination(PathAction::Visit(i)) {
                            widgets::SAssetTileItem::paint_folder(
                                ui,
                                tile,
                                self.view,
                                name,
                                active,
                                folder(i),
                            );
                        }
                    }
                }
            }
            ui.draw.set_clip(r);
            bar.paint(ui, scroll);
            ui.label(
                Rect::new(viewport.min.x, viewport.max.y, r.max.x, r.max.y),
                &view.count_text(),
                slate_core::font::FSlateFontInfo::NORMAL,
                FG,
            );
        }
        if view.shapes {
            Self::drawer_dock_button(ui, r, dock);
        } else {
            ui.button(
                Rect::new(left + 11, y + 73, left + 215, y + 96),
                "     Basic Shapes",
                shapes(true),
                false,
            );
        }
        ui.tool(
            Rect::new(left + 11, y + 97, left + 215, y + 120),
            slate::Icon::Folder,
            view.project,
            shapes(false),
            !view.shapes && view.paths.prefix().is_empty(),
            false,
        );
        let slot = Rect::new(left + 11, y + 73, left + 39, y + 96);
        let tint = ui.icon_highlight(slot, slate::Icon::Box, FG);
        ui.icon(left + 25, y + 84, slate::Icon::Box, tint);
        view.paths.search.paint(
            ui,
            Rect::new(left + 12, y + 44, left + 214, y + 70),
            slate_core::FText::localized("ContentBrowser", "SearchPathsHint", "Search Paths"),
            navigate(PathAction::Search),
            navigate(PathAction::ClearSearch),
        );
        view.paths.paint(
            ui,
            Rect::new(left + 13, y + 120, left + 215, r.max.y - 4),
            navigate,
        );
        ui.draw.set_clip(ui.draw.bounds);
    }
}
