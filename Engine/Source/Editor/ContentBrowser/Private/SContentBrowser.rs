#[path = "SAssetView.rs"]
mod asset;
#[path = "HistoryManager.rs"]
mod history;
#[path = "SPathView.rs"]
mod path;
pub use asset::FAssetView;
pub use path::{PathAction, SPathView};
use slate::{ACCENT, FG, HEADER, MUTED, SCanvas};
use slate_core::{Point, Rect};
pub struct BrowserCommands<A> {
    pub select: fn(usize) -> A,
    pub page: fn(usize) -> A,
    pub shapes: fn(bool) -> A,
    pub search: [A; 2],
    pub navigate: fn(PathAction) -> A,
    pub dock: Option<A>,
}

pub enum BrowserWheel {
    Tree(PathAction),
    Page(usize),
}
pub struct SContentBrowser {
    pub bounds: Rect,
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
    /// Interpret wheel input over the folder pane or the paged tile grid.
    pub fn wheel(&self, p: Point, page: usize, total: usize, delta: i32) -> BrowserWheel {
        let r = self.bounds;
        if p.x < r.min.x + 215 {
            return BrowserWheel::Tree(PathAction::Scroll(
                delta,
                ((r.height() - 124) / 23).max(1) as usize,
            ));
        }
        let capacity = Self::capacity(r);
        let last = total.saturating_sub(1) / capacity;
        BrowserWheel::Page(
            page.min(last)
                .saturating_add_signed(delta as isize)
                .min(last),
        )
    }

    /// Count complete rows and columns with a fallback to one clipped tile.
    fn capacity(r: Rect) -> usize {
        ((r.width() - 225) / 147).max(1) as usize * ((r.height() - 36) / 163).max(1) as usize
    }

    /// Resolve a synchronized asset against the current tile capacity after docking or resizing.
    pub fn synced_page(&self, filtered: &[usize], selected: Option<usize>, page: usize) -> usize {
        selected
            .and_then(|id| filtered.iter().position(|&i| i == id))
            .map_or(page, |i| i / Self::capacity(self.bounds))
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

    /// Page through the indexed project or switch to the local shape palette.
    pub fn project<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        view: FAssetView<'_>,
        commands: BrowserCommands<A>,
    ) {
        let BrowserCommands {
            select,
            page,
            shapes,
            search,
            navigate,
            dock,
        } = commands;
        let r = self.bounds;
        let left = r.min.x - 5;
        let (y, end) = (r.min.y, r.max.x);
        ui.draw.set_clip(r);
        if !view.shapes {
            if dock.is_none() {
                ui.draw.fill(r, slate::PANEL);
            }

            ui.draw.fill(
                Rect::new(left + 10, y + 42, left + 216, r.max.y - 4),
                slate::RECESSED,
            );

            let cols = ((end - left - 230) / 147).max(1) as usize;
            let rows = ((r.height() - 36) / 163).max(1) as usize;
            let count = Self::capacity(r);
            let end = Self::drawer_dock_button(ui, r, dock);
            let pages = view.filtered.len().div_ceil(count).max(1);
            let index = view.page.min(pages - 1);
            let start = index * count;
            let stop = (start + count).min(view.filtered.len());
            if index > 0 {
                ui.button(
                    Rect::new(end - 156, y + 9, end - 124, y + 35),
                    "◀",
                    page(index - 1),
                    false,
                );
            }
            if index + 1 < pages {
                ui.button(
                    Rect::new(end - 40, y + 9, end - 8, y + 35),
                    "▶",
                    page(index + 1),
                    false,
                );
            }
            ui.draw.text(
                end - 115,
                y + 27,
                format!("{} / {pages}", index + 1),
                14,
                FG,
            );
            let field = (end - 510).max(left + 12);
            if field > left + 110 {
                let trail_end = if field - left >= 340 {
                    field - 127
                } else {
                    field - 5
                };
                view.paths
                    .trail(ui, Rect::new(left + 12, y + 9, trail_end, y + 35), navigate);
                if field - left >= 340 {
                    ui.draw
                        .text(field - 119, y + 27, view.count_text(), 13, MUTED);
                }
            }
            let box_left = if field > left + 110 { field } else { left + 12 };
            view.search.paint(
                ui,
                Rect::new(box_left, y + 9, end - 164, y + 35),
                &view.paths.asset_hint(),
                search[0],
                search[1],
            );
            if view.filtered.is_empty() {
                ui.draw.text(left + 234, y + 69, "No matches", 14, MUTED);
            }
            for (n, &i) in view.filtered[start..stop].iter().enumerate() {
                let x = left + 232 + (n % cols) as i32 * 147;
                let top = y + 43 + (n / cols) as i32 * 163;
                let tile = Rect::new(x, top, x + 137, (top + 153).min(r.max.y - 3));
                self.asset_tile(
                    ui,
                    tile,
                    &view.assets[i],
                    select(i),
                    view.selected == Some(i),
                );
            }
            if r.height() >= rows as i32 * 163 + 61
                && let Some(a) = view.selected.and_then(|i| view.assets.get(i))
            {
                ui.draw
                    .text(left + 234, r.max.y - 12, &a.package_name, 13, MUTED);
            }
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
        ui.icon(left + 25, y + 84, slate::Icon::Box, FG);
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

    /// Draw class badges for packages whose thumbnail data is not decoded.
    fn asset_tile<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        tile: Rect,
        asset: &asset_registry::FAssetData,
        select: A,
        active: bool,
    ) {
        let (x, y, b) = (tile.min.x, tile.min.y, tile.max.y);
        ui.hit(tile, select);
        let (color, badge) = match asset.class.as_str() {
            "World" => (0xe89a46, "World"),
            "Blueprint" => (0x5489e5, "BP"),
            "MaterialInstanceConstant" => (0x60bb97, "MI"),
            "StaticMesh" => (0x6ab5c7, "Mesh"),
            "Texture2D" => (0xce6767, "2D"),
            _ => (0x939db8, "Asset"),
        };
        ui.draw.fill(
            tile,
            if active {
                ACCENT
            } else if tile.contains(ui.pointer) {
                0x444444
            } else {
                HEADER
            },
        );
        let mut clip = tile;
        clip.clip(self.bounds);
        ui.draw.set_clip(clip);
        ui.draw
            .fill(Rect::new(x + 3, y + 3, x + 134, b - 47), slate::RECESSED);
        ui.draw
            .fill(Rect::new(x + 3, b - 47, x + 134, b - 44), color);
        if let Some(image) = &asset.thumbnail {
            let h = (b - y - 50).clamp(1, 131);
            let scale = (131.0 / image.width as f32).min(h as f32 / image.height as f32);
            let w = (image.width as f32 * scale).round() as i32;
            let height = (image.height as f32 * scale).round() as i32;
            let left = x + (137 - w) / 2;
            let top = y + 3 + (h - height) / 2;
            ui.draw
                .image(Rect::new(left, top, left + w, top + height), image.clone());
        } else if asset.class == "World" {
            let cy = (y + b - 44) / 2;
            ui.draw.triangle(
                [
                    Point {
                        x: x + 23,
                        y: cy + 22,
                    },
                    Point {
                        x: x + 53,
                        y: cy - 22,
                    },
                    Point {
                        x: x + 85,
                        y: cy + 22,
                    },
                ],
                0xb58049,
            );
            ui.draw.triangle(
                [
                    Point {
                        x: x + 54,
                        y: cy + 22,
                    },
                    Point {
                        x: x + 85,
                        y: cy - 10,
                    },
                    Point {
                        x: x + 113,
                        y: cy + 22,
                    },
                ],
                color,
            );
            ui.draw.triangle(
                [
                    Point {
                        x: x + 43,
                        y: cy - 7,
                    },
                    Point {
                        x: x + 53,
                        y: cy - 22,
                    },
                    Point {
                        x: x + 64,
                        y: cy - 7,
                    },
                ],
                0xf6dfb5,
            );
        } else {
            ui.draw.text(x + 44, (y + b - 44) / 2 + 7, badge, 20, color);
        }
        let label = if asset.name.chars().count() > 16 {
            format!("{}…", asset.name.chars().take(15).collect::<String>())
        } else {
            asset.name.clone()
        };
        ui.draw.text(x + 7, b - 26, label, 14, 0xf0f0f0);
        ui.draw.text(
            x + 7,
            b - 8,
            &asset.class,
            12,
            if active { 0xececec } else { MUTED },
        );
        ui.draw.set_clip(self.bounds);
    }
}
