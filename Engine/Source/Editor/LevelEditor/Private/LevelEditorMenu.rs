use super::{Action, Canvas, SLevelEditor};
use slate::{EUserInterfaceActionType as Kind, FMenuBuilder, Icon, SMenuEntryBlock};
use slate_core::FText;
use ue_engine::EViewModeIndex as Mode;

type Builder = FMenuBuilder<Action>;

/// Bind command text and imagery without dispatching unsupported operations.
fn button(
    menu: &mut Builder,
    label: &str,
    icon: &'static str,
    shortcut: &'static str,
    action: Option<Action>,
) {
    let command = action.unwrap_or(Action::Dismiss);
    let submenu = matches!(command, Action::SubMenu(_)).then_some(command);
    menu.add(
        SMenuEntryBlock {
            label: label.to_owned(),
            command,
            kind: Kind::Button,
            submenu,
        },
        (!icon.is_empty()).then_some(Icon::Class(icon)),
        shortcut,
        action.is_some(),
        submenu.is_some(),
    );
}

/// Resolve editor UI command names through the same resource table as the toolbar.
fn level(key: &str, source: &'static str) -> &'static str {
    FText::by_key("UICommands.LevelEditorActions", key, source)
}

/// Resolve project and main frame actions.
fn frame(key: &str, source: &'static str) -> &'static str {
    FText::by_key("UICommands.MainFrameActions", key, source)
}

/// Resolve grouped viewport visualizers independently of individual view mode enum names.
fn viewport(key: &str, source: &'static str) -> &'static str {
    FText::by_key("UnrealEdViewportToolbar", key, source)
}

/// Resolve native view mode enum labels.
fn mode(key: &str, source: &'static str) -> &'static str {
    FText::by_key(
        "UViewModeUtils",
        &format!("UViewModeUtils_VMI_{key}"),
        source,
    )
}

impl SLevelEditor {
    pub const LEVEL_PICKER: usize = 40;
    pub const ASSET_PICKER: usize = 41;
    pub(super) const MATERIAL_PICKER: usize = 44;

    /// Limit material properties to supported UMaterialInterface assets.
    pub(super) fn material_class(class: &str) -> bool {
        matches!(class, "Material" | "MaterialInstanceConstant")
    }
    const RECENT_PROJECTS: usize = 42;
    const FAVORITE_LEVELS: usize = 43;

    /// Keep the search field active across command navigation and submenu transitions.
    pub(super) fn searchable_menu(&self) -> bool {
        matches!(
            self.menu,
            Some(0 | 10 | Self::LEVEL_PICKER | Self::ASSET_PICKER | Self::MATERIAL_PICKER)
        )
    }

    /// Invalidate keyboard focus whenever filtering changes the command sequence.
    pub(super) fn menu_query_changed(&mut self) {
        self.menu_start = 0;
        self.menu_focus = None;
        self.menu_hover = None;
        self.menu_pending = None;
        self.submenu = None;
    }

    /// Present registry-backed pickers and preserve shortcuts in the parent menu.
    pub(super) fn command_popup(
        &self,
        ui: &mut Canvas,
        anchor: slate::SMenuAnchor,
        id: usize,
    ) -> bool {
        let mut menu = Builder::default();
        match id {
            0 => self.file_commands(&mut menu),
            10 => self.view_commands(&mut menu),
            Self::LEVEL_PICKER | Self::ASSET_PICKER | Self::MATERIAL_PICKER => {
                self.asset_commands(&mut menu, id)
            }
            Self::RECENT_PROJECTS | Self::FAVORITE_LEVELS => {
                self.recent_commands(ui, anchor, id);
                return true;
            }
            _ => return false,
        }
        let search = slate::FMenuSearch {
            field: &self.menu_search,
            focus: Action::MenuSearch,
            clear: Action::ClearMenuSearch,
            first: self.menu_start,
        };
        menu.popup(ui, anchor, Action::Dismiss, search);
        true
    }

    /// Build file sections in main frame order with level editor extensions.
    fn file_commands(&self, menu: &mut Builder) {
        let common =
            |key, source| FText::by_key("UICommands.GlobalEditorCommonCommands", key, source);
        menu.section(FText::by_key("MainFileMenu", "FileOpenHeading", "Open"));
        button(
            menu,
            level("NewLevel", "New Level..."),
            "LevelEditor.NewLevel",
            "CTRL+N",
            Some(Action::New),
        );
        button(
            menu,
            common("OpenLevel", "Open Level..."),
            "SystemWideCommands.OpenLevel",
            "CTRL+O",
            self.assets()
                .iter()
                .any(|a| a.class == "World")
                .then_some(Action::Menu(Self::LEVEL_PICKER)),
        );
        button(
            menu,
            FText::by_key(
                "LevelEditorMenu",
                "FavoriteLevelsSubMenu",
                "Favorite Levels",
            ),
            "MainFrame.FavoriteLevels",
            "",
            Some(Action::SubMenu(Self::FAVORITE_LEVELS)),
        );
        menu.separator();
        button(
            menu,
            common("SummonOpenAssetDialog", "Open Asset..."),
            "SystemWideCommands.SummonOpenAssetDialog",
            "CTRL+P",
            (!self.assets().is_empty()).then_some(Action::Menu(Self::ASSET_PICKER)),
        );
        menu.section(FText::by_key("MainFileMenu", "FileSaveHeading", "Save"));
        button(
            menu,
            level("Save", "Save Current Level"),
            "LevelEditor.Save",
            "CTRL+S",
            None,
        );
        button(
            menu,
            level("SaveAs", "Save Current Level As..."),
            "LevelEditor.SaveAs",
            "CTRL+ALT+S",
            None,
        );
        button(
            menu,
            frame("SaveAll", "Save All"),
            "MainFrame.SaveAll",
            "CTRL+SHIFT+S",
            None,
        );
        button(
            menu,
            frame("ChooseFilesToSave", "Choose Files to Save..."),
            "MainFrame.ChooseFilesToSave",
            "CTRL+ALT+SHIFT+S",
            None,
        );
        menu.section(FText::by_key(
            "LevelEditorMenu",
            "ImportExportHeading",
            "Import/Export",
        ));
        button(
            menu,
            level("ImportScene", "Import Into Level..."),
            "LevelEditor.ImportScene",
            "",
            None,
        );
        button(
            menu,
            level("ExportAll", "Export All..."),
            "LevelEditor.ExportAll",
            "",
            None,
        );
        button(
            menu,
            level("ExportSelected", "Export Selected..."),
            "LevelEditor.ExportSelected",
            "",
            None,
        );
        self.project_commands(menu);
        menu.section(FText::by_key("MainTabMenu", "Exit", "Exit"));
        button(
            menu,
            frame("Exit", "Exit"),
            "MainFrame.Exit",
            "",
            Some(Action::Exit),
        );
    }

    /// Route recent project requests through the existing project switch path.
    fn project_commands(&self, menu: &mut Builder) {
        menu.section(FText::by_key("MainTabMenu", "ProjectHeading", "Project"));
        button(
            menu,
            frame("NewProject", "New Project..."),
            "MainFrame.NewProject",
            "",
            Some(Action::Home(main_frame::EHomeAction::Navigate(
                main_frame::EHomeSection::New,
            ))),
        );
        button(
            menu,
            frame("OpenProject", "Open Project..."),
            "MainFrame.OpenProject",
            "",
            Some(Action::Home(main_frame::EHomeAction::Navigate(
                main_frame::EHomeSection::Projects,
            ))),
        );
        button(
            menu,
            frame("ZipUpProject", "Zip Project"),
            "MainFrame.ZipUpProject",
            "",
            None,
        );
        button(
            menu,
            frame(
                "OpenCurrentProjectDirectory",
                "Open Current Project Directory",
            ),
            "MainFrame.OpenCurrentProjectDirectory",
            "",
            self.project_file
                .is_some()
                .then_some(Action::ProjectDirectory),
        );
        button(
            menu,
            FText::by_key("MainTabMenu", "SwitchProjectSubMenu", "Recent Projects"),
            "MainFrame.RecentProjects",
            "",
            Some(Action::SubMenu(Self::RECENT_PROJECTS)),
        );
    }

    /// Preserve registry indices while ordering names by their virtual package paths.
    fn asset_commands(&self, menu: &mut Builder, picker: usize) {
        let mut items: Vec<_> = self
            .assets()
            .iter()
            .enumerate()
            .filter(|(_, a)| match picker {
                Self::LEVEL_PICKER => a.class == "World",
                Self::MATERIAL_PICKER => Self::material_class(&a.class),
                _ => true,
            })
            .collect();
        items.sort_unstable_by(|a, b| a.1.package_name.cmp(&b.1.package_name));
        for (i, a) in items {
            let key = slate_core::app_style::FAppStyle::thumbnail_key(&a.class);
            let command = if picker == Self::MATERIAL_PICKER {
                Action::AssignMaterial(i)
            } else {
                Action::Asset(i)
            };
            button(menu, &a.package_name, key, "", Some(command));
        }
    }

    /// Read favorites from the active map list and projects from editor history.
    fn recent_commands(&self, ui: &mut Canvas, anchor: slate::SMenuAnchor, id: usize) {
        let mut rows = Vec::new();
        if id == Self::RECENT_PROJECTS {
            for i in 0.. {
                let Some(path) = self.home.project(i) else {
                    break;
                };
                let title = path
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .unwrap_or_default();
                rows.push(SMenuEntryBlock {
                    label: title.into(),
                    kind: Kind::Button,
                    command: Action::OpenRecent(i),
                    submenu: None,
                });
            }
        } else {
            for (i, asset) in self.assets().iter().enumerate() {
                if asset.class == "World" && self.favorite_levels.contains(&asset.package_name) {
                    rows.push(SMenuEntryBlock {
                        label: asset.name.clone(),
                        kind: Kind::Button,
                        command: Action::Asset(i),
                        submenu: None,
                    });
                }
            }
            let active = self.asset.or_else(|| {
                self.world.map_package.as_ref().and_then(|name| {
                    self.package_indices
                        .get(&name.to_ascii_lowercase())
                        .copied()
                })
            });
            if let Some(i) = active
                && let Some(asset) = self.assets().get(i)
                && asset.class == "World"
            {
                rows.push(SMenuEntryBlock {
                    label: asset.name.clone(),
                    kind: Kind::ToggleButton(self.favorite_levels.contains(&asset.package_name)),
                    command: Action::FavoriteLevel(i),
                    submenu: None,
                });
            }
        }
        if rows.is_empty() {
            rows.push(SMenuEntryBlock {
                label: FText::by_key("MultiBox", "NoResults", "No entries").into(),
                command: Action::Dismiss,
                kind: Kind::DisabledButton,
                submenu: None,
            });
        }
        SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[("", rows)]);
    }

    /// Link available view modes and retain disabled entries for unregistered rendering paths.
    fn view_commands(&self, menu: &mut Builder) {
        menu.section(viewport("ViewModeHeader", "View Mode"));
        let modes = [
            (
                Mode::Lit.caption(),
                "EditorViewport.LitMode",
                "ALT+4",
                Some(Mode::Lit),
            ),
            (
                Mode::Unlit.caption(),
                "EditorViewport.UnlitMode",
                "ALT+3",
                Some(Mode::Unlit),
            ),
            (
                Mode::BrushWireframe.caption(),
                "EditorViewport.WireframeMode",
                "ALT+2",
                self.wireframe_supported.then_some(Mode::BrushWireframe),
            ),
            (
                mode("Lit_DetailLighting", "Detail Lighting"),
                "EditorViewport.DetailLightingMode",
                "ALT+5",
                None,
            ),
            (
                Mode::LightingOnly.caption(),
                "EditorViewport.LightingOnlyMode",
                "ALT+6",
                Some(Mode::LightingOnly),
            ),
            (
                mode("ReflectionOverride", "Reflections"),
                "EditorViewport.ReflectionOverrideMode",
                "",
                None,
            ),
            (
                mode("CollisionPawn", "Player Collision"),
                "EditorViewport.CollisionPawn",
                "",
                None,
            ),
            (
                mode("CollisionVisibility", "Visibility Collision"),
                "EditorViewport.CollisionVisibility",
                "",
                None,
            ),
        ];
        for (label, key, shortcut, view) in modes {
            menu.add(
                SMenuEntryBlock {
                    label: label.to_owned(),
                    kind: Kind::RadioButton(view == Some(self.camera.mode)),
                    command: view.map_or(Action::Dismiss, Action::ViewMode),
                    submenu: None,
                },
                Some(Icon::Class(key)),
                shortcut,
                view.is_some(),
                false,
            );
        }
        self.visualizer_commands(menu);
        menu.section(viewport("AdvancedHeader", "Advanced"));
        menu.add(
            SMenuEntryBlock {
                label: viewport("ViewMenuMeshEdges", "Mesh Edges").into(),
                kind: Kind::ToggleButton(self.camera.flags.mesh_edges),
                command: Action::MeshEdges,
                submenu: None,
            },
            Some(Icon::Class("EditorViewport.MeshEdges")),
            "ALT+9",
            true,
            false,
        );
        menu.add(
            SMenuEntryBlock {
                label: FText::by_key(
                    "UICommands.EditorViewportCommands",
                    "ToggleInGameExposure",
                    "Game Settings",
                )
                .into(),
                kind: Kind::ToggleButton(!self.camera.fixed_exposure),
                command: Action::GameExposure,
                submenu: None,
            },
            None,
            "",
            true,
            false,
        );
        menu.add(
            SMenuEntryBlock {
                label: "EV100".into(),
                kind: Kind::Numeric(self.camera.ev100),
                command: Action::ExposureStep(0),
                submenu: None,
            },
            None,
            "",
            true,
            false,
        );
    }

    /// Enable a disclosure arrow only when its visualizer has a registered command list.
    fn visualizer_commands(&self, menu: &mut Builder) {
        for (title, key, child) in [
            (
                viewport("OptimizationSubMenu", "Optimization Viewmodes"),
                "EditorViewport.QuadOverdrawMode",
                None,
            ),
            (
                viewport(
                    "VisualizeGroupedLODDisplayName",
                    "Level of Detail Coloration",
                ),
                "EditorViewport.LODColorationMode",
                None,
            ),
            (
                viewport(
                    "VisualizeGroupedStreamingDeficitDisplayName",
                    "Streaming Deficit",
                ),
                "EditorViewport.LODColorationMode",
                None,
            ),
            (
                viewport("GeometryInspectionDisplayName", "Geometry Inspection"),
                "EditorViewport.GeometryInspectionMode",
                None,
            ),
            (
                Mode::VisualizeBuffer.caption(),
                "EditorViewport.VisualizeBufferMode",
                Some(Action::SubMenu(26)),
            ),
            (
                mode("VisualizeNanite", "Nanite Visualization"),
                "EditorViewport.VisualizeNaniteMode",
                None,
            ),
            ("Lumen", "EditorViewport.VisualizeLumenMode", None),
            ("MegaLights", "", None),
            ("Groom", "", None),
            (
                FText::by_key(
                    "LevelEditorViewportToolbar",
                    "VisualizeVirtualShadowMapViewModeDisplayName",
                    "Virtual Shadow Map",
                ),
                "EditorViewport.VisualizeVirtualShadowMapMode",
                None,
            ),
            (
                FText::by_key(
                    "LevelEditorViewportToolbar",
                    "VirtualTexture_SubMenu",
                    "Virtual Texture",
                ),
                "",
                None,
            ),
            (
                FText::by_key(
                    "LevelEditorViewportToolbar",
                    "VisualizeActorColorationViewModeDisplayName",
                    "Actor Coloration",
                ),
                "EditorViewport.VisualizeActorColorationMode",
                None,
            ),
        ] {
            let selected = child.is_some() && self.camera.mode == Mode::VisualizeBuffer;
            menu.add(
                SMenuEntryBlock {
                    label: title.to_owned(),
                    command: child.unwrap_or(Action::Dismiss),
                    kind: Kind::RadioButton(selected),
                    submenu: child,
                },
                (!key.is_empty()).then_some(Icon::Class(key)),
                "",
                child.is_some(),
                true,
            );
        }
    }
}
