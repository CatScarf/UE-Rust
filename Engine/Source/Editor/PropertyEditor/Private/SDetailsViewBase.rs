use super::{Category, SDetailsView};
use slate::{FG, Icon, MUTED, SCanvas};
use slate_core::{
    FText, Rect, font::FSlateFontInfo as Font, layout::FMargin, style::FStyleColors as Style,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EPropertySection {
    General,
    Actor,
    Lod,
    Misc,
    Physics,
    Rendering,
    Streaming,
    #[default]
    All,
}

impl EPropertySection {
    const ORDER: [Self; 8] = [
        Self::General,
        Self::Actor,
        Self::Lod,
        Self::Misc,
        Self::Physics,
        Self::Rendering,
        Self::Streaming,
        Self::All,
    ];

    /// Resolve the native section namespace independently from category display names.
    fn label(self) -> &'static str {
        let key = match self {
            Self::General => "General",
            Self::Actor => "Actor",
            Self::Lod => "LOD",
            Self::Misc => "Misc",
            Self::Physics => "Physics",
            Self::Rendering => "Rendering",
            Self::Streaming => "Streaming",
            Self::All => return FText::by_key("UObjectSection", "All", "All"),
        };
        FText::by_key("DetailsSections", key, key)
    }

    /// Keep shared categories in each section that registers them.
    pub(super) fn contains(self, key: Category) -> bool {
        match self {
            Self::General => matches!(
                key,
                Category::WorldTransform | Category::Mesh | Category::Materials
            ),
            Self::Rendering => matches!(key, Category::Materials | Category::Rendering),
            Self::Actor => key == Category::Actor,
            Self::Lod => key == Category::Lod,
            Self::Misc => key == Category::Component,
            Self::Physics => key == Category::Collision,
            Self::Streaming => key == Category::WorldPartition,
            Self::All => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EDetailMenu {
    Add,
    Actor,
    Settings,
    Transform(usize),
    Matrix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EDetailAction {
    Section(EPropertySection),
    Menu(EDetailMenu),
    Reset(usize),
    Negate(usize, usize),
    Collapse(bool),
    ToggleSections,
    ToggleModified,
    Dismiss,
    AddScene,
    RemoveScene(usize),
}

#[derive(Default)]
pub struct FDetailsViewConfig {
    pub section: EPropertySection,
    pub menu: Option<EDetailMenu>,
    pub hide_sections: bool,
    pub modified: bool,
}

impl FDetailsViewConfig {
    /// Compare against the native scene component channel defaults.
    pub fn changed(field: usize, pose: &ue_core::transform::FTransform) -> bool {
        match field {
            0 => pose.translation.iter().any(|v| v.abs() > 1e-6),
            1 => pose.rotation.0[..3].iter().any(|v| v.abs() > 1e-6),
            2 => pose.scale.iter().any(|v| (v - 1.).abs() > 1e-6),
            _ => false,
        }
    }
}

const GAP: i32 = 4;
pub(super) const HEIGHT: i32 = 20;
const BUTTON: i32 = 24;
const RIGHT_COLUMN: i32 = 44;

impl<A: Copy> SDetailsView<'_, A> {
    /// Give the property editor a stable extension column before splitting name and value.
    pub(super) fn columns(row: Rect) -> [Rect; 3] {
        let gutter = RIGHT_COLUMN.min(row.width() / 4);
        let split = row.min.x + (row.width() - gutter) / 2;
        let last = row.max.x - gutter;
        let part = |a, b| Rect::new(a, row.min.y, b, row.max.y);
        [
            part(row.min.x, split),
            part(split, last),
            part(last, row.max.x),
        ]
    }

    /// Wrap each section at its own desired width and preserve the inter-slot margin.
    fn section_slots(&self, r: Rect) -> [Rect; 8] {
        let left = r.min.x + 8;
        let right = (r.max.x - 8).max(left);
        let (mut x, mut y) = (left, 0);
        EPropertySection::ORDER.map(|section| {
            let width = (self
                .transform
                .measure(section.label(), Font::SMALL)
                .map_or(20, |m| m.0)
                + 2 * 16)
                .min(right - left);
            if x > left && x + width > right {
                x = left;
                y += HEIGHT + GAP;
            }
            let slot = Rect::new(x, y, x + width, y + HEIGHT);
            x += width + GAP;
            slot
        })
    }

    /// Keep a usable property viewport in small dock wells.
    pub(super) fn section_height(&self, r: Rect) -> i32 {
        if self.root.is_none() || self.config.hide_sections {
            return 0;
        }
        let required = self.section_slots(r)[7].max.y + 2 + 7 - GAP;
        if r.height()
            < self.actor_row(r).height()
                + self.tree_height()
                + required
                + 3 * BUTTON
                + super::FDetailLayout::HEADER
        {
            0
        } else {
            required
        }
    }

    /// Measure the fixed component tree before arranging the property search row.
    pub(super) fn tree_height(&self) -> i32 {
        if self.root.is_some() {
            (1 + i32::from(self.tree.0) + self.children.len() as i32 * i32::from(self.tree.0))
                .min(4)
                * BUTTON
                + 2 * GAP
        } else {
            0
        }
    }

    /// Center a label without allowing negative padding to hide its leading text.
    fn centered(ui: &mut SCanvas<A>, mut slot: Rect, label: &str) {
        let width = ui
            .transform
            .measure(label, Font::SMALL)
            .map_or(slot.width(), |m| m.0);
        slot.min.x += ((slot.width() - width) / 2).max(0);
        ui.label(slot, label, Font::SMALL, FG);
    }

    /// Bind a compact action and its immediate icon legend to the same owner.
    pub(super) fn control(
        &self,
        ui: &mut SCanvas<A>,
        slot: Rect,
        icon: Icon,
        action: EDetailAction,
        active: bool,
    ) {
        ui.hit(slot, (self.detail)(action));
        if active {
            ui.draw.rounded(slot, Style::SELECT, 4);
        }
        let tint = ui.icon_highlight(slot, icon, FG);
        ui.icon(
            slot.min.x + slot.width() / 2,
            slot.min.y + slot.height() / 2,
            icon,
            tint,
        );
    }

    /// Paint the property matrix, modified filter, view settings and section selector.
    pub(super) fn section_selector(&self, ui: &mut SCanvas<A>, r: Rect, search: Rect) {
        use EDetailAction as Cmd;
        let tools = [
            (
                Icon::Class("Icons.PropertyMatrix"),
                Cmd::Menu(EDetailMenu::Matrix),
                false,
            ),
            (
                Icon::Class("Icons.Star"),
                Cmd::ToggleModified,
                self.config.modified,
            ),
            (Icon::Settings, Cmd::Menu(EDetailMenu::Settings), false),
        ];
        let mut x = search.max.x;
        for (icon, cmd, active) in tools {
            self.control(
                ui,
                Rect::new(x, search.min.y, x + BUTTON, search.max.y),
                icon,
                cmd,
                active,
            );
            x += BUTTON;
        }
        if self.section_height(r) == 0 {
            return;
        }
        for (mut slot, section) in self
            .section_slots(r)
            .into_iter()
            .zip(EPropertySection::ORDER)
        {
            slot.min.y += search.max.y + GAP + 2;
            slot.max.y += search.max.y + GAP + 2;
            ui.hit(slot, (self.detail)(Cmd::Section(section)));
            let color = if self.config.section == section {
                Style::PRIMARY
            } else if slot.contains(ui.pointer) {
                Style::HOVER
            } else {
                slate::HEADER
            };
            ui.draw.rounded(slot, Style::OUTLINE, 4);
            ui.draw
                .rounded(FMargin::symmetric(1, 1).inset(slot), color, 3);
            Self::centered(ui, slot, section.label());
        }
    }

    /// Split the actor caption from component, actor and lock controls.
    pub(super) fn actor_buttons(&self, ui: &mut SCanvas<A>, area: Rect) -> Rect {
        let mut name = area;
        let label = FText::by_key("ComponentClassCombo", "Add", "Add");
        let width = BUTTON
            + 2 * GAP
            + ui.transform
                .measure(label, Font::NORMAL)
                .map_or(BUTTON, |m| m.0);
        if area.width() < width + 5 * BUTTON {
            return area;
        }
        let end = area.max.x - 36;
        let left = end - BUTTON - width - GAP;
        let button = Rect::new(left, area.min.y, left + width, area.max.y);
        ui.hit(button, (self.detail)(EDetailAction::Menu(EDetailMenu::Add)));
        ui.draw.rounded(
            button,
            if button.contains(ui.pointer) {
                Style::HOVER
            } else {
                slate::HEADER
            },
            4,
        );
        let mut image = button;
        image.max.x = image.min.x + BUTTON;
        if image.contains(ui.pointer) {
            ui.draw.rounded(image, Style::INPUT, 4);
            ui.hover_icon(image, Icon::Add, Style::ACCENT_GREEN);
        }
        ui.icon(
            image.min.x + BUTTON / 2,
            image.min.y + image.height() / 2,
            Icon::Add,
            Style::ACCENT_GREEN,
        );
        ui.label(
            Rect::new(image.max.x, button.min.y, button.max.x, button.max.y),
            label,
            Font::NORMAL,
            FG,
        );
        self.control(
            ui,
            Rect::new(end - BUTTON, area.min.y, end, area.max.y),
            Icon::More,
            EDetailAction::Menu(EDetailMenu::Actor),
            false,
        );
        name.max.x = left;
        name
    }

    /// Offer channel actions separately from numeric edits and the uniform scale lock.
    pub(super) fn transform_label(
        &self,
        ui: &mut SCanvas<A>,
        mut slot: Rect,
        key: &str,
        field: usize,
        reset: Option<Rect>,
    ) {
        slot.min.x += (slot.width() / 4).min(22);
        slot.max.x -= 2;
        if slot.width() < BUTTON {
            return;
        }
        ui.hit(
            slot,
            (self.detail)(EDetailAction::Menu(EDetailMenu::Transform(field))),
        );
        ui.draw.rounded(slot, Style::OUTLINE, 4);
        ui.draw.rounded(
            FMargin::symmetric(1, 1).inset(slot),
            if slot.contains(ui.pointer) {
                Style::HOVER
            } else {
                Style::INPUT
            },
            3,
        );
        let icon = Rect::new(slot.max.x - HEIGHT, slot.min.y, slot.max.x, slot.max.y);
        ui.label(
            Rect::new(slot.min.x + 2 * GAP, slot.min.y, icon.min.x, slot.max.y),
            key,
            Font::SMALL,
            FG,
        );
        ui.captioned_icon(icon, Icon::SmallChevron, FG, key);
        if let Some(mut end) = reset {
            end.min.x = (end.max.x - BUTTON).max(end.min.x);
            self.control(
                ui,
                end,
                Icon::Class("PropertyWindow.DiffersFromDefault"),
                EDetailAction::Reset(field),
                false,
            );
        }
    }
}
impl<A: Copy> SDetailsView<'_, A> {
    /// Display values from the actor descriptor and the current scene representation.
    pub(super) fn mesh_info(
        &self,
        ui: &mut SCanvas<A>,
        layout: &super::FDetailLayout,
        index: usize,
        mesh: &ue_engine::mesh::FStaticMeshInstance,
    ) {
        let Some(partition) = self.partition else {
            return;
        };
        let actor = &partition.actors[index];
        for kind in [
            Category::Actor,
            Category::Component,
            Category::Collision,
            Category::Lod,
            Category::WorldPartition,
        ] {
            let Some(y) = layout.body(kind) else { continue };
            if y >= ui.draw.clip.max.y || y + 52 <= ui.draw.clip.min.y {
                continue;
            }
            let rows = match kind {
                Category::Actor => [
                    ("Actor", actor.label.clone()),
                    ("Class", FText::class_name(&actor.class).to_owned()),
                ],
                Category::Component => [
                    ("Root", self.root.map_or("", |r| r.name.as_str()).to_owned()),
                    ("Instance Components", self.children.len().to_string()),
                ],
                Category::Collision => [
                    ("Bounds Origin", format!("{:.1?}", mesh.center)),
                    ("Bounds Size", format!("{:.1?}", mesh.size)),
                ],
                Category::Lod => [
                    ("Triangles", mesh.faces().len().to_string()),
                    ("Material Slots", mesh.static_materials.len().to_string()),
                ],
                Category::WorldPartition => [
                    ("Actor Guid", format!("{:08x?}", actor.guid)),
                    ("Folder Guid", format!("{:08x?}", actor.folder)),
                ],
                _ => continue,
            };
            for (row, (label, value)) in rows.into_iter().enumerate() {
                let top = y + row as i32 * 26;
                let [name, mut field, ext] = Self::columns(Rect::new(
                    layout.rect.min.x,
                    top,
                    layout.rect.max.x,
                    top + 26,
                ));
                field.max.x = ext.max.x;
                ui.label(
                    FMargin::symmetric(GAP, 0).inset(name),
                    FText::display_name(label, label),
                    Font::SMALL,
                    MUTED,
                );
                let short = ui.transform.middle_ellipsis(field, &value, Font::SMALL);
                ui.label(field, short.as_deref().unwrap_or(&value), Font::SMALL, FG);
            }
        }
    }
}

impl super::FDetailExpansion {
    /// Apply one fold operation across all categories of the inspected mesh.
    pub fn collapse_mesh(&mut self, collapse: bool) {
        for key in [
            Category::WorldTransform,
            Category::Mesh,
            Category::Materials,
            Category::Rendering,
            Category::Actor,
            Category::Lod,
            Category::Component,
            Category::Collision,
            Category::WorldPartition,
        ] {
            if collapse {
                self.collapsed.insert(key);
            } else {
                self.collapsed.remove(&key);
            }
        }
    }
}
