#[path = "SDetailNameArea.rs"]
mod name_area;
use slate::{FG, HEADER, MUTED, RECESSED, SCanvas};
use slate_core::FText;
use slate_core::Rect;
use slate_core::font::FSlateFontInfo;
use slate_core::layout::{Align, FMargin, SHorizontalBox, Slot};
use ue_engine::mesh::EMeshView;
type TransformControls<A> = (fn(usize, usize) -> A, A);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EDetailCategory {
    Package,
    WorldPartition,
    RegistryTags,
    Root,
    Transform,
    Rendering,
    WorldTransform,
    SkyLight,
    Fog,
    Atmosphere,
    DirectionalLight,
    PointLight,
    SpotLight,
    Bounds,
    Mesh,
}
use EDetailCategory as Category;

#[derive(Default)]
pub struct FDetailExpansion {
    collapsed: std::collections::BTreeSet<Category>,
}
impl FDetailExpansion {
    /// Preserve each category's expansion across actor changes and panel redraws.
    pub fn toggle(&mut self, key: Category) {
        if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
    }
}

#[derive(Default)]
struct FDetailLayout {
    path: Vec<String>,
    rect: Rect,
    heading: i32,
    sections: Vec<(Category, String, Option<i32>)>,
    properties: Option<Category>,
    filtered_rows: std::collections::BTreeMap<Category, Vec<usize>>,
}

impl FDetailLayout {
    const HEADER: i32 = 26;

    /// Paint the same path fragments used to measure the scroll extent.
    fn paint_path<A: Copy>(&self, ui: &mut SCanvas<A>, top: i32) {
        for (i, line) in self.path.iter().enumerate() {
            let y = top + i as i32 * 20;
            ui.label(
                Rect::new(self.rect.min.x + 16, y, self.rect.max.x - 16, y + 20),
                line,
                FSlateFontInfo::NORMAL,
                FG,
            );
        }
    }

    /// Sum measured headers and visible property rows in local units.
    fn height(&self) -> i32 {
        self.heading
            + self
                .sections
                .iter()
                .map(|(_, _, h)| Self::HEADER + h.unwrap_or(0))
                .sum::<i32>()
    }

    /// Match every token against the category, native field name and localized label.
    fn filter(&mut self, query: &str) {
        let query = query.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        if words.is_empty() {
            return;
        }
        let ns = "FComponentTransformDetails";
        self.sections.retain_mut(|(key, title, height)| {
            let labels: &[&str] = match *key {
                Category::WorldTransform => &[
                    FText::localized(ns, "LocationLabel", "Location"),
                    FText::localized(ns, "RotationLabel", "Rotation"),
                    FText::localized(ns, "ScaleLabel", "Scale"),
                ],
                _ => &[],
            };
            let fields: &[&str] = match *key {
                Category::WorldTransform => &["Location", "Rotation", "Scale"],
                Category::Bounds => &["Center", "Size", "Visible"],
                Category::SkyLight => {
                    &["Intensity Scale", "Real Time Capture", "Source", "Visible"]
                }
                Category::Fog => &[
                    "Fog Density",
                    "Fog Height Falloff",
                    "Fog Max Opacity",
                    "Visible",
                ],
                Category::Atmosphere => &[
                    "Ground Radius",
                    "Atmosphere Height",
                    "Mie Anisotropy",
                    "Visible",
                ],
                Category::PointLight => &[
                    "Intensity",
                    "Attenuation Radius",
                    "Source Radius",
                    "Source Length",
                    "Visible",
                ],
                Category::SpotLight => &[
                    "Intensity",
                    "Attenuation Radius",
                    "Source Radius",
                    "Source Length",
                    "Inner Cone Angle",
                    "Outer Cone Angle",
                    "Visible",
                ],
                Category::DirectionalLight => {
                    &["Intensity", "Direction", "Cast Shadows", "Visible"]
                }
                Category::Mesh => &["Static Mesh Triangles Material Slots"],
                _ => return true,
            };
            let rows: Vec<_> = fields
                .iter()
                .enumerate()
                .filter_map(|(index, field)| {
                    let label = labels.get(index).copied().unwrap_or_default();
                    let category = if *key == Category::WorldTransform {
                        "World Transform"
                    } else {
                        ""
                    };
                    let candidate = format!("{category} {title} {field} {label}").to_lowercase();
                    words
                        .iter()
                        .all(|word| candidate.contains(word))
                        .then_some(index)
                })
                .collect();
            if rows.is_empty() {
                return false;
            }
            if *key != Category::Mesh {
                if let Some(size) = height {
                    let count = rows.len() as i32;
                    *size = match *key {
                        Category::WorldTransform => 2 + 25 * count,
                        Category::Bounds => 21 + 33 * count,
                        _ => 16 + 26 * count,
                    };
                }
                self.filtered_rows.insert(*key, rows);
            }
            true
        });
    }

    /// Resolve the displayed row without changing its property binding.
    fn row(&self, key: Category, index: usize) -> Option<i32> {
        self.filtered_rows
            .get(&key)
            .map_or(Some(index as i32), |rows| {
                rows.iter().position(|&id| id == index).map(|i| i as i32)
            })
    }

    /// Locate a category body relative to the scrolled panel origin.
    fn body(&self, key: Category) -> Option<i32> {
        let mut top = self.rect.min.y + self.heading;
        for (id, _, height) in &self.sections {
            top += Self::HEADER;
            if *id == key {
                return height.map(|_| top);
            }
            top += height.unwrap_or(0);
        }
        None
    }
}

pub struct SDetailsView<'a, A> {
    pub numeric: Option<(usize, usize, &'a slate::SSpinBox)>,
    pub name_area_padding: FMargin,
    pub name_edit: (Option<&'a slate::SInlineEditableTextBlock>, A),
    pub lock: (A, bool),
    pub transform: slate_core::FSlateLayoutTransform,
    pub offset: i32,
    pub scroll_action: A,
    pub search: &'a slate::SSearchBox,
    pub search_actions: [A; 2],
    pub expansion: &'a FDetailExpansion,
    pub toggle_category: fn(Category) -> A,
    pub preserve_scale_ratio: bool,
    pub geometry: Option<&'a ue_engine::mesh::FStaticMeshScene>,
    pub partition: Option<&'a ue_engine::partition::UWorldPartition>,
    pub asset: Option<&'a asset_registry::FAssetData>,
    pub earlier: &'a [usize],
    pub actor: Option<(usize, &'a ue_engine::AActor)>,
}
impl<A: Copy> SDetailsView<'_, A> {
    /// Wrap object paths in the available width after subtracting the property row margins.
    fn path_lines(&self, path: &str, width: i32) -> Vec<String> {
        slate::FSlateTextBlockLayout::wrap(path, width - 32, self.transform, FSlateFontInfo::NORMAL)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// Measure category heights before reserving scrollbar space.
    fn sections(&self, width: i32) -> FDetailLayout {
        let mut layout = FDetailLayout::default();
        let mut add = |key, title: String, height| {
            let expanded = !self.expansion.collapsed.contains(&key);
            layout
                .sections
                .push((key, title, expanded.then_some(height)));
        };
        if let Some(asset) = self.asset {
            layout.heading = 47;
            layout.path = self.path_lines(&asset.package_name, width);
            add(
                Category::Package,
                "Package".into(),
                202 + layout.path.len() as i32 * 20,
            );
            if self.partition.is_some() && asset.class == "World" {
                let height = self
                    .geometry
                    .map_or(36, |s| 66 + 20 * s.unresolved.len().min(5) as i32);
                add(Category::WorldPartition, "World Partition".into(), height);
            } else if let Some(record) =
                asset.records.iter().find(|r| r.object_name() == asset.name)
            {
                let tags = record
                    .tags
                    .iter()
                    .filter(|(k, _)| k.as_str() != "ActorMetaData")
                    .count();
                add(
                    Category::RegistryTags,
                    format!("Registry Tags   ({})", record.tags.len()),
                    tags as i32 * 22 + 20,
                );
            }
        } else if let Some((index, _)) = self.actor
            && let Some(p) = self.partition
        {
            layout.heading = 2 * 22;
            add(
                Category::WorldTransform,
                FText::localized("ActorDetails", "TransformCommonCategory", "Transform").into(),
                2 + 3 * 25,
            );
            if !self.earlier.is_empty() {
                layout.filter(self.search.text());
                return layout;
            }
            let label = if let Some(s) = self.geometry {
                if s.mode == EMeshView::Source {
                    "Source"
                } else {
                    "Collision"
                }
            } else if p.runtime_bounds {
                "Runtime"
            } else {
                "Editor"
            };
            let (kind, title) = if p.sky_lights.iter().any(|s| s.owner == index) {
                (Category::SkyLight, "Sky Light".to_string())
            } else if p.fogs.iter().any(|s| s.owner == index) {
                (Category::Fog, "Exponential Height Fog".to_string())
            } else if p.atmospheres.iter().any(|s| s.owner == index) {
                (Category::Atmosphere, "Sky Atmosphere".to_string())
            } else if let Some(light) = p.local_lights.iter().find(|l| l.owner == index) {
                if light.cone_angles.is_some() {
                    (Category::SpotLight, "Spot Light".to_owned())
                } else {
                    (Category::PointLight, "Point Light".to_owned())
                }
            } else if p.lights.iter().any(|s| s.owner == index) {
                (Category::DirectionalLight, "Directional Light".to_string())
            } else {
                (Category::Bounds, format!("{label} Bounds   (cm)"))
            };

            layout.properties = Some(kind);
            let rows = match kind {
                Category::SpotLight => 7,
                Category::PointLight => 5,
                _ => 4,
            };
            add(kind, title, 16 + 26 * rows);
            if kind == Category::Bounds
                && let Some(scene) = self.geometry
                && let Some(mesh) = &scene.components[index]
            {
                let title = if scene.mode == EMeshView::Source {
                    "Mesh Description"
                } else {
                    "Simple Collision"
                };
                let height = if mesh.surface.as_ref().is_some_and(Result::is_err) {
                    150
                } else if mesh.surface.is_some() {
                    127
                } else if mesh.material.is_some() {
                    104
                } else if !mesh.slots.is_empty() {
                    81
                } else {
                    58
                };
                layout.path = self.path_lines(&mesh.package, width);
                add(
                    Category::Mesh,
                    title.into(),
                    height + 20 * layout.path.len().saturating_sub(1) as i32,
                );
            }
            layout.filter(self.search.text());
        } else if self.actor.is_some() {
            layout.heading = 46;
            add(Category::Root, "Root".into(), 36);
            add(Category::Transform, "Transform".into(), 119);
            add(Category::Rendering, "Rendering".into(), 33);
        }
        layout
    }

    /// Place the name area before the filter and the scrollable category list.
    fn actor_row(&self, r: Rect) -> Rect {
        name_area::SDetailNameArea::bounds(r, self.name_area_padding)
    }

    /// Reserve the search row only for connected world actor properties.
    fn filter_rect(&self, r: Rect) -> Option<Rect> {
        if self.asset.is_some() || self.partition.is_none() || self.actor.is_none() {
            return None;
        }
        let top = self.actor_row(r).max.y;
        let mut slot = Slot::fill(1);
        slot.padding = FMargin {
            left: 6,
            top: 6,
            right: 6,
            bottom: 6,
        };
        Some(slot.arrange(Rect::new(r.min.x, top, r.max.x, top + 2 * 6 + 26)))
    }

    /// Separate the fixed search area from the scrollable category list.
    fn arrange(&self, mut r: Rect) -> (FDetailLayout, slate::SScrollBar) {
        if let Some(search) = self.filter_rect(r) {
            r.min.y = (search.max.y + 6).min(r.max.y);
        }
        let view = r;
        let mut layout = self.sections(r.width());
        if layout.height() > r.height() {
            layout = self.sections(r.width() - slate::SScrollBar::SLOT_WIDTH);
        }
        let bar = slate::SScrollBar::vertical(view, layout.height().max(0), self.offset);
        layout.rect = r;
        if bar.range > 0 {
            layout.rect.max.x = bar.track.min.x;
        }
        layout.rect.min.y -= bar.offset;
        (layout, bar)
    }

    /// Use the same track geometry for wheel input and thumb dragging.
    pub fn scrollbar(&self, r: Rect) -> slate::SScrollBar {
        self.arrange(r).1
    }

    /// Arrange a clickable expander and caption within the visible list.
    fn category(&self, ui: &mut SCanvas<A>, r: Rect, key: Category, title: &str, expanded: bool) {
        if r.min.y >= ui.draw.clip.max.y || r.max.y <= ui.draw.clip.min.y {
            return;
        }
        ui.hit(r, (self.toggle_category)(key));
        ui.draw.fill(
            r,
            if r.contains(ui.pointer) {
                slate_core::style::FStyleColors::HOVER
            } else {
                HEADER
            },
        );
        let mut arrow = Slot::auto(16, 16);
        arrow.padding.left = 2;
        arrow.vertical = Align::Center;
        let mut text = Slot::fill(1);
        text.padding.left = 4;
        let cells = SHorizontalBox::on_arrange_children(r, &[arrow, text]);
        ui.icon(
            cells[0].min.x + 8,
            cells[0].min.y + 8,
            slate::Icon::TreeArrow(expanded),
            FG,
        );
        ui.label(cells[1], title, FSlateFontInfo::SMALL_BOLD, FG);
    }
    /// Render visibility as a check box with a separate background and checked brush.
    fn visibility(ui: &mut SCanvas<A>, r: Rect, checked: bool, action: A) {
        use slate_core::style::FStyleColors as Style;
        ui.hit(r, action);
        let mut box_slot = Slot::auto(18, 18);
        box_slot.vertical = Align::Center;
        box_slot.padding.right = 4;
        let cells = SHorizontalBox::on_arrange_children(r, &[box_slot, Slot::fill(1)]);
        let bounds = cells[0];
        ui.draw.rounded(
            bounds,
            if r.contains(ui.pointer) {
                Style::HOVER
            } else {
                Style::OUTLINE
            },
            3,
        );
        ui.draw
            .rounded(FMargin::symmetric(1, 1).inset(bounds), Style::INPUT, 3);
        if checked {
            ui.icon(
                bounds.min.x + 9,
                bounds.min.y + 9,
                slate::Icon::Check,
                Style::PRIMARY,
            );
        }
        ui.label(cells[1], "Visible", FSlateFontInfo::SMALL, FG);
    }

    /// Expose each coordinate as a pair of incremental transform actions.
    pub fn paint(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        movement: fn(usize, i32) -> A,
        controls: TransformControls<A>,
        toggle: fn(usize) -> A,
    ) {
        let saved = ui.draw.clip;
        let (layout, bar) = self.arrange(r);
        ui.draw.fill(r, slate::PANEL);
        if let Some(rect) = self.filter_rect(r) {
            let [focus, clear] = self.search_actions;
            let mut clip = r;
            clip.clip(saved);
            ui.draw.set_clip(clip);
            if let (Some((index, actor)), Some(p)) = (self.actor, self.partition) {
                let kind = &p.actors[index].class;
                let common_class = if self
                    .earlier
                    .iter()
                    .all(|&other| p.actors[other].class == *kind)
                {
                    kind.as_str()
                } else {
                    "Actor"
                };
                let title = if self
                    .earlier
                    .iter()
                    .all(|&other| p.actors[other].label == actor.label)
                {
                    actor.label.as_str()
                } else {
                    ""
                };
                name_area::SDetailNameArea::actor(
                    ui,
                    self.actor_row(r),
                    common_class,
                    title,
                    self.name_edit,
                    self.lock,
                );
            }
            self.search.paint(
                ui,
                rect,
                FText::localized("SDetailsView", "SearchDetailsHint", "Search"),
                focus,
                clear,
            );
        }
        let mut clip = Rect::new(r.min.x, bar.track.min.y, layout.rect.max.x, r.max.y);
        clip.clip(saved);
        ui.draw.set_clip(clip);
        let r = layout.rect;
        let (x, y, right) = (r.min.x, r.min.y, r.max.x);
        let mut top = y + layout.heading;
        for (key, title, height) in &layout.sections {
            let header = Rect::new(x, top, right, top + FDetailLayout::HEADER);
            self.category(ui, header, *key, title, height.is_some());
            top = header.max.y + height.unwrap_or(0);
        }
        if let Some(asset) = self.asset {
            ui.draw.text(x + 16, y + 32, &asset.name, 16, 0xe1e1e1);
            let count = ((r.width() - 35) / 9).max(1) as usize;
            if let Some(y) = layout.body(Category::Package) {
                for (i, (key, value)) in [
                    ("Class", asset.class.clone()),
                    ("Names", asset.names.to_string()),
                    ("Imports", asset.imports.to_string()),
                    ("Exports", asset.exports.to_string()),
                ]
                .into_iter()
                .enumerate()
                {
                    let top = y + 7 + i as i32 * 31;
                    ui.draw.text(x + 16, top + 19, key, 14, FG);
                    ui.draw
                        .fill(Rect::new(x + 120, top, right - 10, top + 25), RECESSED);
                    ui.draw.text(x + 130, top + 18, value, 14, FG);
                }
                ui.draw.text(x + 16, y + 156, "Package path", 14, MUTED);
                layout.paint_path(ui, y + 164);
            }
            if let Some(p) = self.partition
                && asset.class == "World"
            {
                let count = p
                    .actors
                    .iter()
                    .filter(|a| {
                        if p.runtime_bounds {
                            a.runtime.is_some()
                        } else {
                            a.editor.is_some()
                        }
                    })
                    .count();
                let kind = if p.runtime_bounds {
                    "runtime"
                } else {
                    "editor"
                };
                if let Some(y) = layout.body(Category::WorldPartition) {
                    ui.draw.text(
                        x + 16,
                        y + 24,
                        format!(
                            "{} external actors    •    {count} {kind} bounds",
                            p.actors.len()
                        ),
                        14,
                        FG,
                    );
                    if let Some(scene) = self.geometry {
                        let instances = scene.components.iter().flatten().count();
                        ui.draw.text(
                            x + 16,
                            y + 54,
                            format!("{instances} meshes    •    {} triangles", scene.triangles()),
                            14,
                            0x8ce0d5,
                        );
                        for (i, path) in scene.unresolved.iter().take(5).enumerate() {
                            ui.draw.text(
                                x + 16,
                                y + 80 + 20 * i as i32,
                                format!("Unavailable    {path}"),
                                13,
                                MUTED,
                            );
                        }
                    }
                }
            } else if let Some(record) =
                asset.records.iter().find(|r| r.object_name() == asset.name)
                && let Some(y) = layout.body(Category::RegistryTags)
            {
                let mut top = y + 20;
                for (key, value) in record
                    .tags
                    .iter()
                    .filter(|(k, _)| k.as_str() != "ActorMetaData")
                {
                    if top >= r.max.y {
                        break;
                    }
                    let value = value.chars().take(count).collect::<String>();
                    ui.draw
                        .text(x + 16, top, format!("{key}    {value}"), 13, FG);
                    top += 22;
                }
            }
        } else if let Some((index, actor)) = self.actor
            && let Some(p) = self.partition
        {
            self.bounds(ui, &layout, (index, actor), p, toggle, controls);
        } else if let Some((index, actor)) = self.actor {
            ui.draw.text(
                x + 16,
                y + 32,
                format!("◆    {}", actor.label),
                16,
                0xe1e1e1,
            );
            if let Some(y) = layout.body(Category::Root) {
                ui.draw.text(x + 53, y + 13, "Box", 14, FG);
            }
            if let Some(y) = layout.body(Category::Transform) {
                for (axis, color) in [0xea5159, 0x83c744, 0x318ee8].into_iter().enumerate() {
                    let top = y + 7 + axis as i32 * 33;
                    ui.draw.text(
                        x + 16,
                        top + 19,
                        ["Location X", "Location Y", "Location Z"][axis],
                        14,
                        FG,
                    );
                    ui.draw
                        .fill(Rect::new(x + 133, top, right - 10, top + 26), RECESSED);
                    ui.draw
                        .fill(Rect::new(x + 133, top, x + 136, top + 26), color);
                    ui.draw.text(
                        x + 150,
                        top + 18,
                        format!("{:.1} cm", actor.location[axis]),
                        14,
                        FG,
                    );
                    ui.button(
                        Rect::new(right - 74, top, right - 42, top + 26),
                        "−",
                        movement(axis, -10),
                        false,
                    );
                    ui.button(
                        Rect::new(right - 42, top, right - 10, top + 26),
                        "+",
                        movement(axis, 10),
                        false,
                    );
                }
            }
            if let Some(y) = layout.body(Category::Rendering) {
                Self::visibility(
                    ui,
                    Rect::new(x + 10, y + 6, x + 160, y + 33),
                    actor.visible,
                    toggle(index),
                );
            }
        } else {
            let content = Rect::new(x, bar.track.min.y, right, r.max.y);
            name_area::SDetailNameArea::selection_tip(ui, content, self.name_area_padding);
        }
        ui.draw.set_clip(saved);
        bar.paint(ui, self.scroll_action);
    }

    /// Show actual actor pivots independently of the centers of their editor bounds.
    fn bounds(
        &self,
        ui: &mut SCanvas<A>,
        layout: &FDetailLayout,
        (index, actor): (usize, &ue_engine::AActor),
        p: &ue_engine::partition::UWorldPartition,
        toggle: fn(usize) -> A,
        controls: TransformControls<A>,
    ) {
        let r = layout.rect;
        let (x, y) = (r.min.x, r.min.y);
        let desc = &p.actors[index];
        let t = p.transforms[index];
        let class = if self
            .earlier
            .iter()
            .all(|&i| p.actors[i].class == desc.class)
        {
            desc.class.as_str()
        } else {
            "Actor"
        };
        ui.label(
            FMargin::symmetric(6, 0).inset(Rect::new(x, y, r.max.x, y + layout.heading)),
            class,
            FSlateFontInfo::NORMAL,
            MUTED,
        );
        let transform = layout.body(Category::WorldTransform);
        let drawable = self.geometry.map_or_else(
            || actor.size.iter().all(|&v| v > 0.),
            |c| c.components[index].is_some(),
        );
        let (scrub, lock) = controls;
        let ns = "FComponentTransformDetails";
        let [pitch, yaw, roll] = t.rotation.rotator();
        let editable = self.geometry.is_some_and(|scene| {
            (drawable || p.has_sprite(index))
                && self.earlier.iter().all(|&other| {
                    scene.components.get(other).is_some_and(Option::is_some) || p.has_sprite(other)
                })
        });
        let kind = layout.properties;
        let properties = kind.and_then(|k| layout.body(k));
        let mut mixed = [[false; 3]; 3];
        for &other in self.earlier {
            let pose = p.transforms[other];
            let [a, b, c] = pose.rotation.rotator();
            for j in 0..3 {
                mixed[0][j] |= pose.translation[j] != t.translation[j];
                mixed[1][j] |= [c, a, b][j] != [roll, pitch, yaw][j];
                mixed[2][j] |= pose.scale[j] != t.scale[j];
            }
        }
        let fields = [
            (
                FText::localized(ns, "LocationLabel", "Location"),
                t.translation,
            ),
            (
                FText::localized(ns, "RotationLabel", "Rotation"),
                [roll, pitch, yaw],
            ),
            (FText::localized(ns, "ScaleLabel", "Scale"), t.scale),
            ("Center", actor.location.map(f64::from)),
            ("Size", actor.size.map(f64::from)),
        ];
        for (i, (key, values)) in fields.into_iter().enumerate() {
            let top = if i < 3 {
                let Some(y) = transform else {
                    continue;
                };
                let Some(row) = layout.row(Category::WorldTransform, i) else {
                    continue;
                };
                y + 2 + row * 25
            } else {
                if !drawable || kind != Some(Category::Bounds) {
                    break;
                }
                let Some(y) = properties else {
                    break;
                };
                let Some(row) = layout.row(Category::Bounds, i - 3) else {
                    continue;
                };
                y + 7 + row * 33
            };
            ui.draw.text(x + 7, top + 16, key, 13, FG);
            let w = (r.width() - 74) / 3;
            if w < 18 {
                continue;
            }
            if i == 2 && editable && top + 22 <= r.max.y {
                ui.tool(
                    Rect::new(x + 47, top, x + 68, top + 22),
                    slate::Icon::Lock(self.preserve_scale_ratio),
                    "",
                    lock,
                    self.preserve_scale_ratio,
                    false,
                );
            }
            for (j, val) in values.iter().enumerate() {
                let val = if val.abs() < 0.005 { 0. } else { *val };
                let left = x + 70 + j as i32 * w;
                let cell = Rect::new(left, top, left + w - 2, top + 22);
                let active = editable && i < 3;
                if active && cell.max.y <= r.max.y {
                    ui.hit(cell, scrub(i, j));
                    if let Some((field, axis, spin)) = self.numeric
                        && (i, j) == (field, axis)
                    {
                        spin.paint(ui, cell, scrub(i, j));
                        continue;
                    }
                }
                ui.draw.fill(
                    cell,
                    if active && cell.contains(ui.pointer) {
                        HEADER
                    } else {
                        RECESSED
                    },
                );
                ui.draw.fill(
                    Rect::new(left, top, left + 3, top + 22),
                    [0xea5159, 0x83c744, 0x318ee8][j],
                );
                if cell.max.y <= r.max.y {
                    let previous = ui.draw.clip;
                    let mut clip = cell;
                    clip.clip(previous);
                    ui.draw.set_clip(clip);
                    let digits = if w >= 79 || val.abs() < 100. {
                        2
                    } else if val.abs() < 1000. {
                        1
                    } else {
                        0
                    };
                    let value = if i < 3 && mixed[i][j] {
                        let namespace = if i == 1 {
                            "SRotatorInputBox"
                        } else {
                            "SVectorInputBox"
                        };
                        FText::localized(namespace, "MultipleValues", "Multiple Values").to_owned()
                    } else {
                        format!("{val:.digits$}")
                    };
                    ui.draw.text(left + 6, top + 16, value, 12, FG);
                    ui.draw.set_clip(previous);
                }
            }
        }
        if kind == Some(Category::Bounds) {
            if let Some(y) = properties {
                if self
                    .geometry
                    .is_some_and(|scene| scene.components[index].is_none())
                {
                    ui.draw
                        .text(x + 16, y + 28, "No supported geometry", 14, MUTED);
                } else if drawable {
                    if let Some(row) = layout.row(Category::Bounds, 2) {
                        let y = y + 33 * (row - 2);
                        Self::visibility(
                            ui,
                            Rect::new(x + 10, y + 82, x + 185, y + 108),
                            actor.visible,
                            toggle(index),
                        );
                    }
                } else {
                    ui.draw
                        .text(x + 16, y + 102, "No drawable bounds", 14, MUTED);
                }
            }
            if let Some(mesh) = self
                .geometry
                .and_then(|scene| scene.components[index].as_ref())
                && let Some(y) = layout.body(Category::Mesh)
            {
                layout.paint_path(ui, y + 9);
                let y = y + 20 * layout.path.len().saturating_sub(1) as i32;
                ui.draw.text(
                    x + 16,
                    y + 49,
                    format!("{} triangles", mesh.faces().len()),
                    14,
                    0x8ce0d5,
                );
                if !mesh.slots.is_empty() {
                    ui.draw.text(
                        x + 16,
                        y + 72,
                        format!("Material slots    {}", mesh.slots.join(", ")),
                        14,
                        FG,
                    );
                }
                if let Some(path) = &mesh.material {
                    ui.draw.text(
                        x + 16,
                        y + 95,
                        path.rsplit('/').next().unwrap_or(path),
                        14,
                        FG,
                    );
                    if let Some(surface) = &mesh.surface {
                        match surface {
                            Ok(m) if m.program.is_some() => ui.draw.text(
                                x + 16,
                                y + 117,
                                format!(
                                    "{} material instructions",
                                    m.program.as_ref().map_or(0, |p| p.instructions.len())
                                ),
                                13,
                                0x8ce0d5,
                            ),
                            Ok(m) => ui.draw.text(
                                x + 16,
                                y + 117,
                                format!(
                                    "Roughness {:.3}    Metallic {:.3}",
                                    m.inputs.roughness, m.inputs.metallic
                                ),
                                13,
                                0x8ce0d5,
                            ),
                            Err(message) => {
                                ui.draw.text(x + 16, y + 117, "UV checker", 13, 0xe9b457);
                                ui.draw.text(
                                    x + 16,
                                    y + 138,
                                    message.rsplit(": ").next().unwrap_or(message),
                                    13,
                                    MUTED,
                                );
                            }
                        }
                    }
                }
            }
            return;
        }
        let Some(y) = properties else {
            return;
        };
        let Some(key) = kind else { return };
        if let Some(light) = p.local_lights.iter().find(|l| l.owner == index) {
            let fields = [
                ("Intensity", light.units.symbol()),
                ("Attenuation Radius", "cm"),
                ("Source Radius", "cm"),
                ("Source Length", "cm"),
                ("Inner Cone Angle", "°"),
                ("Outer Cone Angle", "°"),
            ];
            let count = if light.cone_angles.is_some() { 6 } else { 4 };
            if let Some(row) = layout.row(key, count) {
                let top = y + 4 + 26 * row;
                Self::visibility(
                    ui,
                    Rect::new(x + 10, top, x + 185, top + 26),
                    light.visible,
                    toggle(index),
                );
            }
            for (field, (label, unit)) in fields.into_iter().take(count).enumerate() {
                let Some(row) = layout.row(key, field) else {
                    continue;
                };
                let Some(value) = light.scalar(field) else {
                    continue;
                };
                let top = y + 4 + 26 * row;
                let split = x + r.width() / 2;
                let cell = Rect::new(split, top, r.max.x - 6, top + 22);
                ui.label(
                    Rect::new(x + 10, top, split, top + 22),
                    label,
                    FSlateFontInfo::NORMAL,
                    FG,
                );
                if cell.width() < 18 {
                    continue;
                }
                let action = scrub(3, field);
                if cell.max.y <= r.max.y {
                    ui.hit(cell, action);
                    if let Some((3, active, spin)) = self.numeric
                        && active == field
                    {
                        spin.paint(ui, cell, action);
                        continue;
                    }
                }
                ui.draw.fill(
                    cell,
                    if cell.contains(ui.pointer) {
                        HEADER
                    } else {
                        RECESSED
                    },
                );
                ui.label(
                    FMargin::symmetric(4, 0).inset(cell),
                    &format!("{value:.2} {unit}"),
                    FSlateFontInfo::NORMAL,
                    FG,
                );
            }
            return;
        }
        let (values, visible) = if let Some(light) = p.sky_lights.iter().find(|l| l.owner == index)
        {
            (
                [
                    format!("Intensity Scale    {:.2}", light.intensity),
                    format!("Real Time Capture    {}", light.real_time_capture),
                    if light.captured_scene {
                        "Source    Captured Scene"
                    } else {
                        "Source    Specified Cubemap"
                    }
                    .into(),
                ],
                light.visible,
            )
        } else if let Some(fog) = p.fogs.iter().find(|s| s.owner == index) {
            (
                [
                    format!("Fog Density    {:.4}", fog.density),
                    format!("Fog Height Falloff    {:.3}", fog.falloff),
                    format!("Fog Max Opacity    {:.3}", fog.opacity),
                ],
                fog.visible,
            )
        } else if let Some(sky) = p.atmospheres.iter().find(|s| s.owner == index) {
            (
                [
                    format!("Ground Radius    {:.2} km", sky.bottom_radius),
                    format!("Atmosphere Height    {:.2} km", sky.atmosphere_height),
                    format!("Mie Anisotropy    {:.3}", sky.anisotropy),
                ],
                sky.visible,
            )
        } else if let Some(light) = p.lights.iter().find(|l| l.owner == index) {
            (
                [
                    format!("Intensity    {:.2} lux", light.intensity),
                    format!("Direction    {:.2?}", light.direction),
                    format!("Cast Shadows    {}", light.cast_shadows),
                ],
                light.visible,
            )
        } else {
            return;
        };
        for (field, value) in values.into_iter().enumerate() {
            if let Some(row) = layout.row(key, field) {
                ui.draw.text(x + 16, y + 23 + row * 26, value, 14, FG);
            }
        }
        if let Some(row) = layout.row(key, 3) {
            let top = y + 4 + row * 26;
            Self::visibility(
                ui,
                Rect::new(x + 10, top, x + 185, top + 26),
                visible,
                toggle(index),
            );
        }
    }
}
