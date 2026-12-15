#[path = "UserInterface/PropertyEditor/SPropertyEditorAsset.rs"]
mod asset_field;
#[path = "SDetailNameArea.rs"]
mod name_area;
#[path = "SDetailsViewBase.rs"]
mod view;
use slate::{FG, HEADER, MUTED, RECESSED, SCanvas};
use slate_core::FText;
use slate_core::Rect;
use slate_core::font::FSlateFontInfo;
use slate_core::layout::{Align, FMargin, SHorizontalBox, Slot};
use ue_engine::mesh::EMeshView;
pub use view::{EDetailAction, EDetailMenu, EPropertySection, FDetailsViewConfig};
type TransformControls<A> = (fn(usize, usize) -> A, A);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EDetailCategory {
    Package,
    WorldPartition,
    RegistryTags,
    Actor,
    Lod,
    Collision,
    Component,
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
    Materials,
}
use EDetailCategory as Category;

impl EDetailCategory {
    /// Keep native property identities, fallback labels and visual row indices together.
    fn fields(self) -> &'static [(&'static str, &'static str)] {
        const VISIBLE: (&str, &str) = ("SceneComponent:bVisible", "Visible");
        const INTENSITY: (&str, &str) = ("LightComponentBase:Intensity", "Intensity");
        const RADIUS: (&str, &str) = (
            "LocalLightComponent:AttenuationRadius",
            "Attenuation Radius",
        );
        const SOURCE: (&str, &str) = ("PointLightComponent:SourceRadius", "Source Radius");
        const LENGTH: (&str, &str) = ("PointLightComponent:SourceLength", "Source Length");
        match self {
            Self::WorldTransform => &[
                ("LocationLabel", "Location"),
                ("RotationLabel", "Rotation"),
                ("ScaleLabel", "Scale"),
                ("SceneComponent:Mobility", "Mobility"),
            ],
            Self::Bounds => &[("Center", "Center"), ("Size", "Size"), VISIBLE],
            Self::SkyLight => &[
                ("LightComponentBase:Intensity", "Intensity Scale"),
                ("SkyLightComponent:bRealTimeCapture", "Real Time Capture"),
                ("SkyLightComponent:SourceType", "Source"),
                VISIBLE,
            ],
            Self::Fog => &[
                ("ExponentialHeightFogComponent:FogDensity", "Fog Density"),
                (
                    "ExponentialHeightFogComponent:FogHeightFalloff",
                    "Fog Height Falloff",
                ),
                (
                    "ExponentialHeightFogComponent:FogMaxOpacity",
                    "Fog Max Opacity",
                ),
                VISIBLE,
            ],
            Self::Atmosphere => &[
                ("SkyAtmosphereComponent:BottomRadius", "Ground Radius"),
                (
                    "SkyAtmosphereComponent:AtmosphereHeight",
                    "Atmosphere Height",
                ),
                ("SkyAtmosphereComponent:MieAnisotropy", "Mie Anisotropy"),
                VISIBLE,
            ],
            Self::PointLight => &[INTENSITY, RADIUS, SOURCE, LENGTH, VISIBLE],
            Self::SpotLight => &[
                INTENSITY,
                RADIUS,
                SOURCE,
                LENGTH,
                ("SpotLightComponent:InnerConeAngle", "Inner Cone Angle"),
                ("SpotLightComponent:OuterConeAngle", "Outer Cone Angle"),
                VISIBLE,
            ],
            Self::DirectionalLight => &[
                INTENSITY,
                ("Direction", "Direction"),
                ("LightComponentBase:CastShadows", "Cast Shadows"),
                VISIBLE,
            ],
            Self::Mesh => &[("StaticMeshComponent:StaticMesh", "Static Mesh")],
            Self::Materials => &[("MeshComponent:OverrideMaterials", "Materials")],
            Self::Rendering => &[VISIBLE],
            _ => &[],
        }
    }

    /// Resolve the label used for both search and painting.
    fn label(self, index: usize) -> &'static str {
        let (key, fallback) = self.fields()[index];
        if self == Self::WorldTransform && index < 3 {
            FText::localized("FComponentTransformDetails", key, fallback)
        } else {
            FText::display_name(key, fallback)
        }
    }
}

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
    mobility: bool,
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
        self.sections.retain_mut(|(key, title, height)| {
            let fields = if *key == Category::WorldTransform && !self.mobility {
                &key.fields()[..3]
            } else {
                key.fields()
            };
            if *key == Category::Materials && self.filtered_rows.contains_key(key) {
                return true;
            }
            if fields.is_empty() {
                let title = title.to_lowercase();
                return words.iter().all(|word| title.contains(word));
            }
            let rows: Vec<_> = fields
                .iter()
                .enumerate()
                .filter_map(|(index, (native, field))| {
                    let label = key.label(index);
                    let category = if *key == Category::WorldTransform {
                        "World Transform"
                    } else {
                        ""
                    };
                    let candidate =
                        format!("{category} {title} {native} {field} {label}").to_lowercase();
                    words
                        .iter()
                        .all(|word| candidate.contains(word))
                        .then_some(index)
                })
                .collect();
            if rows.is_empty() {
                return false;
            }
            if !matches!(*key, Category::Mesh | Category::Materials) {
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

    /// Retain original slot numbers while filtering by localized fields, names and asset paths.
    fn filter_materials(
        &mut self,
        mesh: &ue_engine::mesh::FStaticMeshInstance,
        query: &str,
        modified: bool,
    ) {
        if !modified && query.trim().is_empty() {
            return;
        }
        let Some((_, title, height)) = self
            .sections
            .iter_mut()
            .find(|(k, _, _)| *k == Category::Materials)
        else {
            return;
        };
        let query = query.to_lowercase();
        let mut rows = Vec::new();
        for (index, slot) in mesh.static_materials.iter().enumerate() {
            if modified && !mesh.is_overridden(index) {
                continue;
            }
            let candidate = format!(
                "{} {title} Materials OverrideMaterials {index} {} {} {}",
                Category::Materials.label(0),
                slot.name,
                slot.imported_name,
                slot.interface.as_deref().unwrap_or("None")
            )
            .to_lowercase();
            if query.split_whitespace().all(|w| candidate.contains(w)) {
                rows.push(index)
            }
        }
        if rows.is_empty() {
            self.sections
                .retain(|(key, _, _)| *key != Category::Materials);
            return;
        }
        if let Some(h) = height {
            *h = asset_field::ROW_HEIGHT * rows.len() as i32
        }
        self.filtered_rows.insert(Category::Materials, rows);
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
    pub config: &'a FDetailsViewConfig,
    pub detail: fn(EDetailAction) -> A,
    pub children: &'a [ue_engine::scene_component::USceneComponent],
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
    pub assets: &'a [asset_registry::FAssetData],
    pub package_indices: &'a std::collections::HashMap<String, usize>,
    pub root: Option<&'a ue_engine::scene_component::USceneComponent>,
    pub tree: (bool, A),
    pub mobility: fn(ue_engine::scene_component::EComponentMobility) -> A,
    pub property_asset: fn(usize) -> A,
    pub pick_material: fn(usize) -> A,
    pub reset_material: fn(usize) -> A,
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
            layout.mobility = self.root.is_some();
            layout.heading = if layout.mobility { 0 } else { 2 * 22 };
            add(
                Category::WorldTransform,
                FText::localized("ActorDetails", "TransformCommonCategory", "Transform").into(),
                2 + (3 + i32::from(layout.mobility)) * 25,
            );
            if !self.earlier.is_empty() {
                if let Some(scene) = self.geometry
                    && let Some(mesh) = scene.components.get(index).and_then(Option::as_ref)
                    && !mesh.static_materials.is_empty()
                    && self.earlier.iter().all(|&i| {
                        scene
                            .components
                            .get(i)
                            .and_then(Option::as_ref)
                            .is_some_and(|s| s.package == mesh.package)
                    })
                {
                    layout.properties = Some(Category::Rendering);
                    add(
                        Category::Materials,
                        FText::by_key("UObjectCategory", "Materials", "Materials").into(),
                        asset_field::ROW_HEIGHT * mesh.static_materials.len() as i32,
                    );
                    layout.filter_materials(mesh, self.search.text(), self.config.modified);
                }
                layout.filter(self.search.text());
                return layout;
            }
            if let Some(mesh) = self
                .geometry
                .and_then(|scene| scene.components[index].as_ref())
            {
                layout.properties = Some(Category::Rendering);
                add(
                    Category::Mesh,
                    FText::by_key("UObjectCategory", "StaticMesh", "Static Mesh").into(),
                    asset_field::ROW_HEIGHT,
                );
                if !mesh.static_materials.is_empty() {
                    add(
                        Category::Materials,
                        FText::by_key("UObjectCategory", "Materials", "Materials").into(),
                        asset_field::ROW_HEIGHT * mesh.static_materials.len() as i32,
                    );
                }
                add(
                    Category::Rendering,
                    FText::by_key("UObjectCategory", "Rendering", "Rendering").into(),
                    16 + 26,
                );
                if layout.mobility {
                    for (key, title, rows) in [
                        (Category::Actor, "Actor", 2),
                        (Category::Lod, "LOD", 2),
                        (Category::Component, "Component", 2),
                        (Category::Collision, "Collision", 2),
                        (Category::WorldPartition, "World Partition", 2),
                    ] {
                        add(
                            key,
                            FText::by_key("UObjectCategory", title, title).into(),
                            rows * 26,
                        );
                    }
                }
                if layout.mobility {
                    layout
                        .sections
                        .retain(|(key, _, _)| self.config.section.contains(*key));
                }
                layout.filter_materials(mesh, self.search.text(), self.config.modified);
                layout.filter(self.search.text());
                if self.config.modified {
                    let mut rows = layout
                        .filtered_rows
                        .remove(&Category::WorldTransform)
                        .unwrap_or_else(|| vec![0, 1, 2]);
                    rows.retain(|&i| FDetailsViewConfig::changed(i, &p.transforms[index]));
                    layout.sections.retain_mut(|(key, _, h)| {
                        if *key == Category::Materials {
                            return true;
                        }
                        if *key != Category::WorldTransform || rows.is_empty() {
                            return false;
                        }
                        if let Some(height) = h {
                            *height = 2 + 25 * rows.len() as i32;
                        }
                        true
                    });
                    layout.filtered_rows.insert(Category::WorldTransform, rows);
                }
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
            let kind = if p.sky_lights.iter().any(|s| s.owner == index) {
                Category::SkyLight
            } else if p.fogs.iter().any(|s| s.owner == index) {
                Category::Fog
            } else if p.atmospheres.iter().any(|s| s.owner == index) {
                Category::Atmosphere
            } else if let Some(light) = p.local_lights.iter().find(|l| l.owner == index) {
                if light.cone_angles.is_some() {
                    Category::SpotLight
                } else {
                    Category::PointLight
                }
            } else if p.lights.iter().any(|s| s.owner == index) {
                Category::DirectionalLight
            } else {
                Category::Bounds
            };
            layout.properties = Some(kind);
            let rows = if kind == Category::Bounds {
                4
            } else {
                kind.fields().len() as i32
            };
            let title = match kind {
                Category::Fog => {
                    FText::display_name("ExponentialHeightFog", "Exponential Height Fog").to_owned()
                }
                Category::Atmosphere => {
                    FText::display_name("SkyAtmosphere", "Sky Atmosphere").to_owned()
                }
                Category::Bounds => format!(
                    "{label} {}   (cm)",
                    FText::by_key("UObjectCategory", "Bounds", "Bounds")
                ),
                _ => FText::by_key("UObjectCategory", "Light", "Light").to_owned(),
            };
            add(kind, title, 16 + 26 * rows);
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
        let top = self.actor_row(r).max.y + self.tree_height();
        let mut slot = Slot::fill(1);
        slot.padding = FMargin {
            left: 6,
            top: 6,
            right: 6,
            bottom: 6,
        };
        let tools = if self.root.is_some() { 3 * 24 } else { 0 };
        Some(slot.arrange(Rect::new(r.min.x, top, r.max.x - tools, top + 2 * 6 + 24)))
    }

    /// Separate the fixed search area from the scrollable category list.
    fn arrange(&self, mut r: Rect) -> (FDetailLayout, slate::SScrollBar) {
        if let Some(search) = self.filter_rect(r) {
            r.min.y = (search.max.y + 6 + self.section_height(r)).min(r.max.y);
        }
        let view = r;
        let mut layout = self.sections(r.width());
        if layout.height() > r.height() {
            layout = self.sections(r.width() - slate::SScrollBar::SLOT_WIDTH);
        }
        let bar = slate::SScrollBar::vertical(view, layout.height().max(0), self.offset);
        layout.rect = r;
        // Keep numeric columns stable when filtering removes the last scrollable row.
        if bar.range > 0 || self.root.is_some() {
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
        let mut arrow = Slot::auto(16, 16);
        arrow.padding.left = 2;
        arrow.vertical = Align::Center;
        let mut text = Slot::fill(1);
        text.padding.left = 4;
        let cells = SHorizontalBox::on_arrange_children(r, &[arrow, text]);
        let over_caption = r.contains(ui.pointer) && !cells[0].contains(ui.pointer);
        ui.draw.fill(
            r,
            if over_caption {
                slate_core::style::FStyleColors::HOVER
            } else {
                HEADER
            },
        );
        ui.captioned_icon(cells[0], slate::Icon::TreeArrow(expanded), FG, title);
        ui.label(cells[1], title, FSlateFontInfo::SMALL_BOLD, FG);
    }
    /// Render visibility as a check box with a separate background and checked brush.
    fn visibility(ui: &mut SCanvas<A>, r: Rect, checked: bool, action: A) {
        ui.hit(r, action);
        let mut box_slot = Slot::auto(18, 18);
        box_slot.vertical = Align::Center;
        box_slot.padding.right = 4;
        let cells = SHorizontalBox::on_arrange_children(r, &[box_slot, Slot::fill(1)]);
        Self::check_box(ui, cells[0], checked, r.contains(ui.pointer));
        ui.label(
            cells[1],
            FText::display_name("SceneComponent:bVisible", "Visible"),
            FSlateFontInfo::SMALL,
            FG,
        );
    }

    /// Paint the check mark independently of the row's input binding.
    fn check_box(ui: &mut SCanvas<A>, bounds: Rect, checked: bool, hovered: bool) {
        use slate_core::style::FStyleColors as Style;
        ui.draw.rounded(
            bounds,
            if hovered {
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
                let area = self.actor_row(r);
                let name = if let Some(root) = self.root {
                    let tree = Rect::new(
                        r.min.x,
                        area.max.y,
                        r.max.x,
                        area.max.y + self.tree_height(),
                    );
                    self.component_tree(
                        ui,
                        FMargin::symmetric(4, 0).inset(tree),
                        common_class,
                        title,
                        &root.name,
                    );
                    self.section_selector(ui, r, rect);
                    self.actor_buttons(ui, area)
                } else {
                    area
                };
                name_area::SDetailNameArea::actor(
                    ui,
                    area,
                    name.max.x,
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
        if self.root.is_none() {
            ui.label(
                FMargin::symmetric(6, 0).inset(Rect::new(x, y, r.max.x, y + layout.heading)),
                FText::class_name(class),
                FSlateFontInfo::NORMAL,
                MUTED,
            );
        }
        let transform = layout.body(Category::WorldTransform);
        let drawable = self.geometry.map_or_else(
            || actor.size.iter().all(|&v| v > 0.),
            |c| c.components[index].is_some(),
        );
        if let Some(root) = self.root
            && let Some(y) = transform
            && let Some(row) = layout.row(Category::WorldTransform, 3)
        {
            let top = y + 2 + row * 25;
            self.mobility_row(ui, Rect::new(x, top, r.max.x, top + 22), root.mobility);
        }
        let (scrub, lock) = controls;
        let [pitch, yaw, roll] = t.rotation.rotator();
        let editable = self.geometry.is_some_and(|scene| {
            (drawable || p.has_editor_primitive(index))
                && self.earlier.iter().all(|&other| {
                    scene.components.get(other).is_some_and(Option::is_some)
                        || p.has_editor_primitive(other)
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
            (Category::WorldTransform.label(0), t.translation),
            (Category::WorldTransform.label(1), [roll, pitch, yaw]),
            (Category::WorldTransform.label(2), t.scale),
            (Category::Bounds.label(0), actor.location.map(f64::from)),
            (Category::Bounds.label(1), actor.size.map(f64::from)),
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
            let row = Rect::new(x, top, r.max.x, top + 22);
            let [mut name, mut input, extension] = Self::columns(row);
            let mut lock_slot = name;
            if i == 2 && editable {
                lock_slot.min.x = lock_slot.max.x - 20;
                name.max.x = lock_slot.min.x;
            }
            if i < 3 {
                let changed = FDetailsViewConfig::changed(i, &t) || mixed[i].iter().any(|v| *v);
                self.transform_label(ui, name, key, i, (editable && changed).then_some(extension));
            } else {
                ui.label(name, key, FSlateFontInfo::SMALL, FG);
            }
            input.min.x += (input.width() / 8).min(12);
            let mut value = Slot::fill(1);
            value.padding.right = 2;
            let cells = SHorizontalBox::on_arrange_children(input, &[value; 3]);
            if cells[2].width() < 12 {
                continue;
            }
            if i == 2 && editable && row.max.y <= r.max.y {
                ui.tool(
                    lock_slot,
                    slate::Icon::Lock(self.preserve_scale_ratio),
                    "",
                    lock,
                    self.preserve_scale_ratio,
                    false,
                );
            }
            for (j, number) in values.into_iter().enumerate() {
                let cell = cells[j];
                let value = if i < 3 && mixed[i][j] {
                    let namespace = if i == 1 {
                        "SRotatorInputBox"
                    } else {
                        "SVectorInputBox"
                    };
                    FText::localized(namespace, "MultipleValues", "Multiple Values").to_owned()
                } else {
                    let number = if number.abs() < 0.005 { 0. } else { number };
                    let digits = if cell.width() >= 79 || number.abs() < 100. {
                        2
                    } else if number.abs() < 1000. {
                        1
                    } else {
                        0
                    };
                    format!("{number:.digits$}")
                };
                let action = (editable && i < 3 && cell.max.y <= r.max.y).then(|| scrub(i, j));
                let edit = self
                    .numeric
                    .and_then(|(field, axis, spin)| ((i, j) == (field, axis)).then_some(spin));
                slate::SNumericEntryBox {
                    action,
                    edit,
                    axis: Some(j),
                }
                .paint(ui, cell, &value);
            }
        }
        if kind == Some(Category::Rendering) {
            if let Some(mesh) = self
                .geometry
                .and_then(|scene| scene.components[index].as_ref())
            {
                if self.earlier.is_empty() {
                    self.mesh_info(ui, layout, index, mesh);
                }
                if let Some(top) = layout.body(Category::Mesh) {
                    self.paint_reference(
                        ui,
                        r,
                        top,
                        Category::Mesh.label(0),
                        Some(&mesh.package),
                        None,
                    );
                }
                if let Some(top) = layout.body(Category::Materials) {
                    for (i, slot) in mesh.static_materials.iter().enumerate() {
                        let Some(row) = layout.row(Category::Materials, i) else {
                            continue;
                        };
                        let y = top + row * asset_field::ROW_HEIGHT;
                        if y >= ui.draw.clip.max.y {
                            break;
                        }
                        if y + asset_field::ROW_HEIGHT <= ui.draw.clip.min.y {
                            continue;
                        }
                        let name = if slot.name.is_empty() {
                            format!("[{i}]")
                        } else {
                            format!("[{i}] {}", slot.name)
                        };
                        self.paint_reference(
                            ui,
                            r,
                            y,
                            &name,
                            slot.interface.as_deref(),
                            Some((i, mesh.is_overridden(i))),
                        );
                    }
                }
            }
            if let Some(y) = properties {
                Self::visibility(
                    ui,
                    Rect::new(x + 10, y + 8, r.max.x, y + 34),
                    actor.visible,
                    toggle(index),
                );
            }
            return;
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

            return;
        }
        let Some(y) = properties else {
            return;
        };
        let Some(key) = kind else { return };
        let local = p.local_lights.iter().find(|l| l.owner == index);
        let (values, visible) = if let Some(light) = local {
            let units = [light.units.symbol(), "cm", "cm", "cm", "°", "°"];
            let values = units
                .iter()
                .enumerate()
                .filter_map(|(field, unit)| light.scalar(field).map(|v| format!("{v:.2} {unit}")))
                .collect::<Vec<_>>();
            (values, light.visible)
        } else if let Some(light) = p.sky_lights.iter().find(|l| l.owner == index) {
            let source = if light.captured_scene {
                FText::display_name("ESkyLightSourceType::SLS_CapturedScene", "Captured Scene")
            } else {
                FText::display_name(
                    "ESkyLightSourceType::SLS_SpecifiedCubemap",
                    "Specified Cubemap",
                )
            };
            (
                vec![
                    format!("{:.2}", light.intensity),
                    String::new(),
                    source.to_owned(),
                ],
                light.visible,
            )
        } else if let Some(fog) = p.fogs.iter().find(|s| s.owner == index) {
            (
                vec![
                    format!("{:.4}", fog.density),
                    format!("{:.3}", fog.falloff),
                    format!("{:.3}", fog.opacity),
                ],
                fog.visible,
            )
        } else if let Some(sky) = p.atmospheres.iter().find(|s| s.owner == index) {
            (
                vec![
                    format!("{:.2} km", sky.bottom_radius),
                    format!("{:.2} km", sky.atmosphere_height),
                    format!("{:.3}", sky.anisotropy),
                ],
                sky.visible,
            )
        } else if let Some(light) = p.lights.iter().find(|l| l.owner == index) {
            (
                vec![
                    format!("{:.2} lux", light.intensity),
                    format!("{:.2?}", light.direction),
                    String::new(),
                ],
                light.visible,
            )
        } else {
            return;
        };
        if let Some(row) = layout.row(key, values.len()) {
            let top = y + 4 + 26 * row;
            Self::visibility(
                ui,
                Rect::new(x + 10, top, x + 185, top + 26),
                visible,
                toggle(index),
            );
        }
        for (field, value) in values.into_iter().enumerate() {
            let Some(row) = layout.row(key, field) else {
                continue;
            };
            let top = y + 4 + 26 * row;
            let line = FMargin::symmetric(6, 0).inset(Rect::new(x, top, r.max.x, top + 22));
            let cells = SHorizontalBox::on_arrange_children(line, &[Slot::fill(1), Slot::fill(1)]);
            ui.label(cells[0], key.label(field), FSlateFontInfo::SMALL, FG);
            let cell = cells[1];
            if cell.width() < 18 {
                continue;
            }
            let checked = match (key, field) {
                (Category::SkyLight, 1) => p
                    .sky_lights
                    .iter()
                    .find(|l| l.owner == index)
                    .map(|l| l.real_time_capture),
                (Category::DirectionalLight, 2) => p
                    .lights
                    .iter()
                    .find(|l| l.owner == index)
                    .map(|l| l.cast_shadows),
                _ => None,
            };
            if let Some(checked) = checked {
                let mut slot = Slot::auto(18, 18);
                slot.vertical = Align::Center;
                slot.horizontal = Align::Start;
                Self::check_box(ui, slot.arrange(cell), checked, false);
            } else if key == Category::SkyLight && field == 2
                || key == Category::DirectionalLight && field == 1
            {
                ui.label(cell, &value, FSlateFontInfo::SMALL, FG);
            } else {
                let editable = local.is_some()
                    || (field == 0
                        && matches!(key, Category::DirectionalLight | Category::SkyLight));
                let action = (editable && cell.max.y <= r.max.y).then(|| scrub(3, field));
                let edit = self.numeric.and_then(|(row, index, spin)| {
                    (editable && row == 3 && index == field).then_some(spin)
                });
                slate::SNumericEntryBox {
                    action,
                    edit,
                    axis: None,
                }
                .paint(ui, cell, &value);
            }
        }
    }
}
