use slate::{ACCENT, FG, HEADER, MUTED, PANEL, RECESSED, SCanvas};
use slate_core::{Point, Rect};
pub struct SContentBrowser {
    pub bounds: Rect,
}
impl SContentBrowser {
    /// Show the built-in shape palette and instantiate assets on click.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, spawn: fn(usize) -> A, add: A) {
        let r = self.bounds;
        let y = r.min.y;
        ui.draw.set_clip(r);
        ui.draw.fill(r, PANEL);
        ui.tab(Rect::new(5, y, r.max.x, y + 30), "Content Browser", "▣");
        ui.button(Rect::new(14, y + 35, 96, y + 60), "+   Add", add, false);
        ui.draw
            .text(120, y + 53, "Content    /    Basic Shapes", 14, FG);
        ui.draw
            .fill(Rect::new(10, y + 67, 216, r.max.y - 4), RECESSED);
        ui.draw.text(22, y + 89, "▾   Content", 14, FG);
        ui.draw.fill(Rect::new(11, y + 98, 215, y + 121), ACCENT);
        ui.draw.text(43, y + 115, "Basic Shapes", 14, 0xffffff);
        for (i, name) in ["Cube", "Column", "Platform"].into_iter().enumerate() {
            let x = 233 + i as i32 * 121;
            let top = y + 68;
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
                .fill(Rect::new(x + 3, top + 3, x + 108, top + h), RECESSED);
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
        if r.height() > 230 {
            ui.draw.text(235, r.max.y - 11, "3 items", 13, MUTED);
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

pub struct FAssetView<'a> {
    pub project: &'a str,
    pub assets: &'a [asset_registry::FAssetData],
    pub selected: Option<usize>,
    pub page: usize,
    pub shapes: bool,
}

impl SContentBrowser {
    /// Page through the indexed project or switch to the local shape palette.
    pub fn project<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        view: FAssetView<'_>,
        select: fn(usize) -> A,
        page: fn(usize) -> A,
        shapes: fn(bool) -> A,
    ) {
        let r = self.bounds;
        let (y, end) = (r.min.y, r.max.x);
        ui.draw.set_clip(r);
        if !view.shapes {
            ui.draw.fill(r, PANEL);
            ui.tab(Rect::new(5, y, end, y + 30), "Content Browser", "▣");
            ui.draw
                .fill(Rect::new(10, y + 67, 216, r.max.y - 4), RECESSED);
            ui.draw.text(22, y + 89, "▾   Content", 14, FG);
            let count = ((end - 230) / 147).max(1) as usize;
            let pages = view.assets.len().div_ceil(count).max(1);
            let index = view.page.min(pages - 1);
            let start = index * count;
            let stop = (start + count).min(view.assets.len());
            if index > 0 {
                ui.button(
                    Rect::new(end - 156, y + 34, end - 124, y + 60),
                    "◀",
                    page(index - 1),
                    false,
                );
            }
            if index + 1 < pages {
                ui.button(
                    Rect::new(end - 40, y + 34, end - 8, y + 60),
                    "▶",
                    page(index + 1),
                    false,
                );
            }
            ui.draw.text(
                end - 115,
                y + 52,
                format!("{} / {pages}", index + 1),
                14,
                FG,
            );
            ui.draw.text(
                21,
                y + 52,
                format!(
                    "{}    /    Content      •      {} packages",
                    view.project,
                    view.assets.len()
                ),
                14,
                FG,
            );
            for i in start..stop {
                let x = 232 + (i - start) as i32 * 147;
                let tile = Rect::new(x, y + 68, x + 137, (y + 221).min(r.max.y - 3));
                self.asset_tile(
                    ui,
                    tile,
                    &view.assets[i],
                    select(i),
                    view.selected == Some(i),
                );
            }
            if r.height() > 248
                && let Some(a) = view.selected.and_then(|i| view.assets.get(i))
            {
                ui.draw.text(234, r.max.y - 12, &a.package_name, 13, MUTED);
            }
        }
        if !view.shapes {
            ui.button(
                Rect::new(11, y + 98, 215, y + 121),
                "     Basic Shapes",
                shapes(true),
                false,
            );
        }
        ui.button(
            Rect::new(11, y + 122, 215, y + 145),
            &format!("     {}", view.project),
            shapes(false),
            !view.shapes,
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
            .fill(Rect::new(x + 3, y + 3, x + 134, b - 47), RECESSED);
        ui.draw
            .fill(Rect::new(x + 3, b - 47, x + 134, b - 44), color);
        if let Some(image) = &asset.thumbnail {
            let h = (b - y - 50).min(131);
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
