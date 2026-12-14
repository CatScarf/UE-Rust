use super::{Action, Canvas, SLevelEditor};
use property_editor::{EDetailAction as Cmd, EDetailMenu as Menu, FDetailsViewConfig};
use slate_core::{
    FText, Rect, font::FSlateFontInfo as Font, layout::FMargin, style::FStyleColors as Style,
};
use ue_core::transform::FQuat;

impl SLevelEditor {
    /// Capture the locked Details selection when opening the picker.
    pub(super) fn material_selection(&self, slot: usize) -> Option<(Vec<usize>, usize)> {
        let (active, others) = self.detail_selection();
        let active = active?;
        self.world
            .geometry
            .as_ref()?
            .components
            .get(active)?
            .as_ref()?
            .static_materials
            .get(slot)?;
        Some((others.iter().copied().chain([active]).collect(), slot))
    }

    /// Compile the selected asset through the same mount chain as level loading.
    pub(super) fn change_material(
        &mut self,
        actors: &[usize],
        slot: super::EMaterialTarget,
        asset: Option<usize>,
    ) {
        let path = if let Some(id) = asset {
            let Some(item) = self
                .assets()
                .get(id)
                .filter(|a| Self::material_class(&a.class))
            else {
                self.error = Some(format!("Invalid material asset {id}"));
                return;
            };
            Some(item.package_name.clone())
        } else {
            None
        };
        let mounts = self.mounts.as_ref();
        let result = self.transactions.set_material(
            &mut self.world,
            actors,
            slot,
            path.as_deref(),
            self.default_surface.as_deref(),
            |name| {
                let mounts = mounts.ok_or("Missing project mounts")?;
                let file = mounts
                    .resolve(name)
                    .map_err(|e| format!("Resolve {name}: {e}"))?
                    .ok_or_else(|| format!("Missing material {name}"))?;
                let graph = ue_engine::material_input::FMaterialGraph::load_mounted(
                    &file,
                    Some(name),
                    |p| mounts.resolve(p),
                )
                .map_err(|e| format!("Read {name}: {e}"))?;
                graph.surface.map_err(|e| format!("Compile {name}: {e}"))
            },
        );
        if let Err(e) = result {
            self.error = Some(format!("Edit material {slot:?}: {e}"))
        }
    }

    /// Route commands to the pinned details selection independently of the viewport.
    pub(super) fn detail_action(&mut self, cmd: Cmd) {
        let previous = self.details_config.menu.take();
        match cmd {
            Cmd::Dismiss => return,
            Cmd::Menu(menu) => {
                if previous != Some(menu) {
                    self.details_config.menu = Some(menu);
                }
                return;
            }
            Cmd::Section(section) => self.details_config.section = section,
            Cmd::ToggleSections => {
                self.details_config.hide_sections = !self.details_config.hide_sections;
                self.details_config.section = Default::default();
            }
            Cmd::ToggleModified => self.details_config.modified = !self.details_config.modified,
            Cmd::Collapse(collapse) => {
                let expansion = if self.filtering_details() {
                    &mut self.filtered_expansion
                } else {
                    &mut self.detail_expansion
                };
                expansion.collapse_mesh(collapse);
            }
            Cmd::Reset(field) | Cmd::Negate(field, _) => {
                let axis = if let Cmd::Negate(_, axis) = cmd {
                    Some(axis)
                } else {
                    None
                };
                if let Err(e) = self.edit_transform_channel(field, axis) {
                    self.error = Some(format!("Update transform channel: {e}"));
                }
                return;
            }
            Cmd::AddScene | Cmd::RemoveScene(_) => {
                let (Some(index), []) = self.detail_selection() else {
                    return;
                };
                let remove = if let Cmd::RemoveScene(id) = cmd {
                    Some(id)
                } else {
                    None
                };
                match self
                    .transactions
                    .edit_components(&mut self.world, index, remove)
                {
                    Ok(()) => self.component_tree_collapsed = false,
                    Err(e) => self.error = Some(format!("Edit scene component: {e}")),
                }
            }
        }
        self.detail_offset = 0;
    }

    /// Record all affected channels in one atomic transform transaction.
    fn edit_transform_channel(
        &mut self,
        field: usize,
        negate: Option<usize>,
    ) -> Result<(), String> {
        if field > 2 || negate.is_some_and(|axis| axis > 2) {
            return Err("Invalid transform coordinate".into());
        }
        let (Some(active), others) = self.detail_selection() else {
            return Ok(());
        };
        let p = self.world.partition.as_ref().ok_or("No active partition")?;
        let mut changes = std::collections::BTreeMap::new();
        for i in others.iter().copied().chain([active]) {
            let mut pose = *p
                .transforms
                .get(i)
                .ok_or_else(|| format!("Missing actor transform {i}"))?;
            if negate.is_none() && !FDetailsViewConfig::changed(field, &pose) {
                continue;
            }
            if let Some(axis) = negate {
                if Self::component(&pose, field, axis) == 0. {
                    continue;
                }
                match field {
                    0 => pose.translation[axis] *= -1.,
                    1 => {
                        let mut angles = pose.rotation.rotator();
                        angles[[2, 0, 1][axis]] *= -1.;
                        pose.rotation = FQuat::from_rotator(angles);
                    }
                    _ => pose.scale[axis] *= -1.,
                }
            } else {
                match field {
                    0 => pose.translation = [0.; 3],
                    1 => pose.rotation = FQuat::from_rotator([0.; 3]),
                    _ => pose.scale = [1.; 3],
                }
            }
            changes.insert(i, pose);
        }
        if !changes.is_empty() {
            self.transactions
                .transform(&mut self.world, changes)
                .map_err(|e| format!("Apply channel {field}: {e}"))?;
            self.end_axis();
        }
        Ok(())
    }

    /// Build entries from the active details view without changing the selection.
    fn detail_entries(&self, menu: Menu) -> Vec<(String, Action)> {
        let mut entries = Vec::new();
        let mut entry = |text: &str, cmd| entries.push((text.to_owned(), Action::Detail(cmd)));
        match menu {
            Menu::Add => entry(FText::class_name("SceneComponent"), Cmd::AddScene),
            Menu::Actor => {
                entries.push((
                    FText::by_key("GenericCommands", "Rename", "Rename").into(),
                    Action::ActorName,
                ));
                entries.push((
                    FText::by_key("SDetailsView", "Lock", "Lock").into(),
                    Action::LockDetails,
                ));
                if self.locked_details.is_empty() {
                    entries.push(("Frame Selection".into(), Action::FrameSelection));
                }
            }
            Menu::Settings => {
                entry(
                    if self.details_config.hide_sections {
                        "Show Sections"
                    } else {
                        "Hide Sections"
                    },
                    Cmd::ToggleSections,
                );
                entry(
                    FText::by_key("SDetailsView", "CollapseAll", "Collapse All"),
                    Cmd::Collapse(true),
                );
                entry(
                    FText::by_key("SDetailsView", "ExpandAll", "Expand All"),
                    Cmd::Collapse(false),
                );
            }
            Menu::Transform(field) => {
                entry(
                    FText::by_key(
                        "PropertyCustomizationHelpers",
                        "ResetToDefault",
                        "Reset to Default",
                    ),
                    Cmd::Reset(field),
                );
                for (axis, name) in ["X", "Y", "Z"].iter().enumerate() {
                    entry(&format!("Negate {name}"), Cmd::Negate(field, axis));
                }
            }
            Menu::Matrix => {
                if let (Some(i), Some(p)) =
                    (self.detail_selection().0, self.world.partition.as_ref())
                    && let Some(t) = p.transforms.get(i)
                {
                    for (field, key) in ["Location", "Rotation", "Scale"].iter().enumerate() {
                        let name = FText::by_key(
                            "FComponentTransformDetails",
                            &format!("{key}Label"),
                            key,
                        );
                        for (axis, label) in ["X", "Y", "Z"].iter().enumerate() {
                            entries.push((
                                format!("{name} {label}    {:.3}", Self::component(t, field, axis)),
                                Action::EditNumber(field, axis),
                            ));
                        }
                    }
                }
            }
        }
        entries
    }

    /// Keep popups in the host window and above the property tree clip.
    pub(super) fn detail_popup(&self, ui: &mut Canvas) {
        let Some(menu) = self.details_config.menu else {
            return;
        };
        let Some(anchor) = ui.anchor(Action::Detail(Cmd::Menu(menu))) else {
            return;
        };
        let entries = self.detail_entries(menu);
        if entries.is_empty() {
            return;
        }
        let saved = ui.draw.clip;
        let bounds = ui.draw.bounds;
        let width = entries
            .iter()
            .filter_map(|(s, _)| ui.transform.measure(s, Font::NORMAL).map(|m| m.0 + 32))
            .max()
            .unwrap_or(160)
            .max(160)
            .min(bounds.width());
        let height = entries.len() as i32 * 24 + 8;
        let x = anchor.min.x.min(bounds.max.x - width).max(bounds.min.x);
        let y = if anchor.max.y + height <= bounds.max.y {
            anchor.max.y
        } else {
            (anchor.min.y - height).max(bounds.min.y)
        };
        let panel = Rect::new(x, y, x + width, y + height);
        ui.draw.set_clip(bounds);
        ui.hit(panel, Action::Detail(Cmd::Dismiss));
        ui.draw.rounded(panel, Style::OUTLINE, 4);
        ui.draw
            .rounded(FMargin::symmetric(1, 1).inset(panel), Style::DROPDOWN, 3);
        for (n, (title, action)) in entries.into_iter().enumerate() {
            let top = y + 4 + 24 * n as i32;
            let row = Rect::new(x + 4, top, x + width - 4, top + 24);
            ui.hit(row, action);
            if row.contains(ui.pointer) {
                ui.draw.rounded(row, Style::HOVER, 3);
            }
            ui.label(
                FMargin::symmetric(8, 0).inset(row),
                &title,
                Font::NORMAL,
                slate::FG,
            );
        }
        ui.draw.set_clip(saved);
    }
}
