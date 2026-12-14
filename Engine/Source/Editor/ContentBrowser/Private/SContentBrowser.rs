#[path = "ContentBrowserConfig.rs"]
mod config;
#[path = "Menus/ContentBrowserMenus.rs"]
mod menus;
pub use config::{AssetSort, BrowserAction, BrowserMenu, FContentBrowserConfig};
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
    pub browser: fn(BrowserAction) -> A,
    pub select: fn(usize) -> A,
    pub preview_sound: fn(usize) -> A,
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
        if p.x < self.asset_panel().min.x {
            return BrowserWheel::Tree(PathAction::Scroll(
                delta,
                ((self.bounds.height() - 3 * (menus::BUTTON + 2 * menus::GAP) - 2 - 2 * path::ROW)
                    / path::ROW)
                    .max(1) as usize,
            ));
        }
        let step = (delta as f32 * slate::SScrollBar::WHEEL_STEP).round() as i32;
        BrowserWheel::Scroll(bar.offset.saturating_add(step).clamp(0, bar.range))
    }

    /// Exclude the path tree, toolbar and asset count from the tile viewport.
    pub fn asset_area(&self) -> Rect {
        let mut r = self.asset_panel();
        r.min.x += 2;
        r.max.x -= 2;
        r.min.y += menus::TOOLBAR + menus::BUTTON + menus::GAP;
        r.max.y -= menus::FOOTER;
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

    /// Allocate the legacy path view width and leave room for one tile in narrow docks.
    fn asset_panel(&self) -> Rect {
        let mut panel = self.bounds;
        if !self.view.sources_hidden {
            let space = panel.width() - self.view.stride().0 - slate::SScrollBar::SLOT_WIDTH;
            panel.min.x += 230.min(space.max(0)) + 2;
        }
        panel
    }

    /// Arrange the sources, native toolbar, virtualized asset rows and status line in one view.
    pub fn project<A: Copy + PartialEq>(
        &self,
        ui: &mut SCanvas<A>,
        view: FAssetView<'_>,
        commands: BrowserCommands<A>,
    ) {
        let r = self.bounds;
        let saved = ui.draw.clip;
        ui.draw.set_clip(r);
        if view.shapes {
            ui.tool(
                Rect::new(r.min.x + 6, r.min.y + 96, r.min.x + 210, r.min.y + 120),
                slate::Icon::Folder,
                view.project,
                (commands.shapes)(false),
                false,
                false,
            );
            ui.draw.set_clip(saved);
            return;
        }
        if commands.dock.is_none() {
            ui.draw.fill(r, slate::PANEL);
        }
        let panel = self.asset_panel();
        if !self.view.sources_hidden {
            let tree = Rect::new(r.min.x, r.min.y, panel.min.x - 2, r.max.y);
            view.paths.sources(ui, tree, &view, &commands);
            ui.draw.fill(
                Rect::new(tree.max.x, r.min.y, panel.min.x, r.max.y),
                slate::RECESSED,
            );
        }
        self.toolbar(ui, &view, &commands);
        let BrowserCommands {
            select,
            preview_sound,
            folder,
            scroll,
            ..
        } = commands;
        let cols = self.columns();
        let (width, height) = self.view.stride();
        let bar = self.scrollbar(view.filtered, view.synced, view.offset);
        let start = (bar.offset / height) as usize * cols;
        let inset = bar.offset % height;
        let rows = (bar.track.height().max(0) + inset + height - 1) / height;
        let stop = (start + rows as usize * cols).min(view.filtered.len());
        let mut viewport = self.asset_area();
        viewport.max.x = bar.track.min.x;
        viewport.clip(r);
        ui.draw.set_clip(viewport);
        if view.filtered.is_empty() {
            ui.draw.text(
                viewport.min.x + menus::GAP,
                viewport.min.y + menus::BUTTON,
                "No matches",
                14,
                MUTED,
            );
        }
        for (n, &item) in view.filtered[start.min(stop)..stop].iter().enumerate() {
            let x = viewport.min.x + menus::GAP + (n % cols) as i32 * width;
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
                .paint(ui, select(i), preview_sound(i), view.playing == Some(i)),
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
            Rect::new(
                viewport.min.x + menus::GAP,
                viewport.max.y,
                r.max.x,
                r.max.y,
            ),
            &view.count_text(),
            slate_core::font::FSlateFontInfo::NORMAL,
            FG,
        );

        self.popup(ui, &view, &commands);
        ui.draw.set_clip(saved);
    }
}
