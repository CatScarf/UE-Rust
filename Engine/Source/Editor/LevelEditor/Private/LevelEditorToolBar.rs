use super::ELevelViewportType;
use super::{Action, Canvas, Panel, SLevelEditor};
use slate::{EUserInterfaceActionType as Entry, SMenuEntryBlock};
use slate::{FG, Icon, PANEL};
use slate_core::FText;
use slate_core::Rect;
use slate_core::style::FStyleColors as Style;
use ue_engine::{EViewModeIndex as Mode, mesh::EMeshView};

use slate_core::font::FSlateFontInfo;
use slate_core::layout::{FMargin, SHorizontalBox, Slot};

const MENUS: [(usize, &str, &str, &str); 9] = [
    (0, "File", "MainMenu", "FileMenu"),
    (1, "Edit", "MainMenu", "EditMenu"),
    (2, "Window", "MainMenu", "WindowMenu"),
    (3, "Tools", "MainMenu", "ToolsMenu"),
    (4, "Build", "LevelEditorMenu", "BuildMenu"),
    (12, "Platforms", "FTurnkeySupportModule", "PlatformMenu"),
    (5, "Select", "LevelEditorMenu", "SelectMenu"),
    (
        SLevelEditor::ACTOR_MENU,
        "Actor",
        "LevelViewportContextMenu",
        "ActorContextMenuTitle",
    ),
    (SLevelEditor::HELP_MENU, "Help", "MainMenu", "HelpMenu"),
];

impl SLevelEditor {
    pub const ACTOR_MENU: usize = 34;
    pub const PLAY_MENU: usize = 35;
    pub const HELP_MENU: usize = 14;
    pub(super) const BADGE_MENU: usize = 36;

    /// Resolve the viewport toolbar's tooltip through the loaded editor culture.
    pub(super) fn viewport_tip(action: Action) -> Option<&'static str> {
        let (key, source) = match action {
            Action::Menu(7) => ("CameraSubmenuTooltip", "Camera options"),
            Action::Menu(10) => (
                "ViewModesSubmenuTooltip",
                "View mode settings for the current viewport.",
            ),
            Action::Menu(8) => (
                "ShowSubmenuTooltip",
                "Show flags related to the current viewport",
            ),
            Action::Menu(25) => (
                "PerformanceAndScalabilitySubmenuTooltip",
                "Performance and scalability tools tied to this viewport.",
            ),
            Action::Menu(15) => (
                "CameraSpeedSubMenu_ToolTip",
                "Set the camera speed.\nShortcut: Hold either mouse button and use the scroll wheel.",
            ),
            Action::SpeedReset => (
                "LowCameraSpeedWarningTooltip",
                "Camera speed is extremely low. This might cause imperceptible camera movements.\nClick to reset camera speed to its default.",
            ),
            _ => return None,
        };
        Some(FText::localized("UnrealEdViewportToolbar", key, source))
    }

    /// Resolve the legend from the control actually painted, including disabled and split buttons.
    pub(super) fn paint_icon_tip(&self, ui: &mut Canvas, tip: slate::SToolTip<Action>) {
        use content_browser::{BrowserAction as Cmd, BrowserMenu as Menu};
        if let Some(Action::PreviewSound(index)) = tip.owner
            && let Some(asset) = self.assets().get(index)
        {
            let (key, title) = if self.sound.playing() == Some(index) {
                ("Thumbnail_StopSoundToolTip", "Stop selected sound")
            } else {
                ("Thumbnail_PlaySoundToolTip", "Play selected sound")
            };
            tip.paint(
                ui,
                FText::by_key("AssetTypeActions", key, title),
                &asset.name,
            );
            return;
        }
        if let Some(Action::Log(command)) = tip.owner {
            use status_bar::{ELogAction as Log, ELogMenu as Menu};
            let (key, title, info) = match command {
                Log::Menu(Menu::Filters) => (
                    "Filters",
                    "Filters",
                    "Filter log messages by severity and category.",
                ),
                Log::Menu(Menu::Settings) => (
                    "SettingsButton",
                    "Settings",
                    "Configure timestamps, go to the end or clear the log.",
                ),
                Log::Menu(Menu::History) => (
                    "ConsoleCommandExecutorDisplayName",
                    "Cmd",
                    "Recall a recent console command.",
                ),
                Log::Dock => (
                    "DockInLayout",
                    "Dock in Layout",
                    "Dock the output log in the current layout.",
                ),
                Log::Search => (
                    "SearchLogHint",
                    "Search Log",
                    "Match text or exclude a term with a leading minus sign.",
                ),
                _ => return,
            };
            tip.paint(ui, FText::by_key("SOutputLog", key, title), info);
            return;
        }
        if let Some(Action::Detail(command)) = tip.owner {
            use property_editor::{EDetailAction as D, EDetailMenu as M};
            let (title, help) = match command {
                D::Menu(M::Add) => (
                    FText::by_key("ComponentClassCombo", "Add", "Add"),
                    "Attach a new scene component to this actor.",
                ),
                D::Menu(M::Settings) => (
                    "View Options",
                    "Change the visible sections or fold property categories.",
                ),
                D::Menu(M::Actor) => ("Actor Actions", "Rename or lock the inspected actor."),
                D::Menu(M::Matrix) => (
                    "Transform Matrix",
                    "Inspect or edit individual transform coordinates.",
                ),
                D::ToggleModified => (
                    "Modified Properties",
                    "Show transform channels with non-default values.",
                ),
                D::Reset(_) => (
                    "Reset to Default",
                    "Restore all three coordinates in this row.",
                ),
                D::RemoveScene(_) => ("Remove Component", "Detach this instance component."),
                _ => return,
            };
            tip.paint(ui, title, help);
            return;
        }
        if let Some(Action::Browser(command)) = tip.owner {
            let (key, title, help) = match command {
                Cmd::Menu(Menu::Add) => (
                    "AddAssetButton",
                    "Add",
                    "Create a folder or add the current source to favorites.",
                ),
                Cmd::Menu(Menu::Import) => (
                    "Import",
                    "Import",
                    "Import a native package into this folder.",
                ),
                Cmd::Menu(Menu::Filter) => (
                    "Filters",
                    "Filters",
                    "Filter the current folder by asset type.",
                ),
                Cmd::Menu(Menu::Sort) => ("Sort", "Sort", "Choose an asset sort order."),
                Cmd::Menu(Menu::Settings) => {
                    ("Settings", "Settings", "Configure sources and folders.")
                }
                Cmd::Menu(Menu::History) => (
                    "SearchHistory",
                    "Search History",
                    "Reuse a recent asset search.",
                ),
                Cmd::Menu(Menu::Paths(_)) => ("Path", "Path", "Browse child folders."),
                Cmd::Fab => ("Fab", "Fab", "Open Fab in your browser."),
                Cmd::Lock => {
                    tip.paint(
                        ui,
                        FText::by_key("ContentBrowser", "Lock", "Lock"),
                        FText::by_key(
                            "ContentBrowser",
                            "LockToggleTooltip",
                            "Ignore Find in Content Browser requests.",
                        ),
                    );
                    return;
                }
                Cmd::SaveCollection => (
                    "Collections",
                    "Collections",
                    "Keep the current folder and filters as a dynamic collection.",
                ),
                _ => return,
            };
            let ns = if key == "Import" {
                "ContentBrowserAssetDataSource"
            } else {
                "ContentBrowser"
            };
            tip.paint(
                ui,
                FText::by_key(ns, key, title),
                FText::by_key(ns, &format!("{key}Tooltip"), help),
            );
            return;
        }
        let viewport = "UICommands.EditorViewportCommands";
        let play = "UICommands.PlayWorld";
        let level = "UICommands.LevelEditorActions";
        let bar = "UnrealEdViewportToolbar";
        let main = "LevelEditorToolBar";
        let outliner = "SSceneOutliner";
        let (ns, key, title, help, chord) = match tip.icon {
            Icon::SaveAll => {
                tip.paint(
                    ui,
                    FText::by_key("ContentBrowser", "SaveAll", "Save All"),
                    FText::by_key(
                        "ContentBrowser",
                        "SaveDirtyPackagesTooltip",
                        "Save all modified assets.",
                    ),
                );
                return;
            }
            Icon::Asset(_) => {
                if let Some(Action::Asset(index) | Action::PropertyAsset(index)) = tip.owner
                    && let Some(asset) = self.assets().get(index)
                {
                    let description = format!(
                        "{}\n{}",
                        FText::class_name(&asset.class),
                        asset.package_name
                    );
                    tip.paint_with_image(ui, &asset.name, &description, asset.thumbnail.as_ref());
                }
                return;
            }
            Icon::Class(key) => {
                let name = key.strip_prefix("ClassIcon.").unwrap_or(key);
                let title = FText::class_name(name);
                let help = FText::by_key("UObjectShortTooltips", name, "");
                let help = if help.is_empty() {
                    let full = FText::by_key("UObjectToolTips", name, name);
                    full.split_once("\n\n")
                        .or_else(|| full.split_once("\r\n\r\n"))
                        .map_or(full, |(first, _)| first)
                        .trim()
                } else {
                    help
                };
                tip.paint(ui, title, if title == help { "" } else { help });
                return;
            }
            Icon::Layout => (
                "ContentBrowser",
                "DockInLayout",
                "Dock in Layout",
                "Copy drawer settings into a docked Content Browser.",
                "",
            ),
            Icon::ContentBrowser if tip.owner == Some(Action::ContentDrawer) => {
                let name = FText::by_key(
                    "StatusBar",
                    "StatusBar_ContentBrowserButton",
                    "Content Drawer",
                );
                let help = FText::by_key(
                    "StatusBar",
                    "StatusBar_ContentBrowserDrawerToolTip",
                    "Browse project content ({0}).",
                )
                .replace("{0}", "Ctrl+Space");
                tip.paint(ui, name, &help);
                return;
            }
            Icon::OutputLog => {
                let name = FText::by_key("StatusBar", "StatusBar_OutputLogButton", "Output Log");
                let help = FText::by_key(
                    "StatusBar",
                    "StatusBar_OutputLogButtonTip",
                    "Cycle through the command box and log ({0}) or toggle the log directly ({1}).",
                )
                .replace("{0}", "`")
                .replace("{1}", "Alt+`");
                tip.paint(ui, name, &help);
                return;
            }
            Icon::Terminal => (
                "SOutputLog",
                "ConsoleCommandExecutorDisplayName",
                "Cmd",
                "Enter an editor console command.",
                "`",
            ),
            Icon::Diagnostics => (
                "EditorPerformance",
                "Diagnostics",
                "Diagnostics",
                "Inspect editor platform and rendering information.",
                "",
            ),
            Icon::AssetStatus(false) => (
                "UnsavedAssetsTracker",
                "All_Saved",
                "All Saved",
                "No unsaved asset changes.",
                "",
            ),
            Icon::AssetStatus(true) => (
                "UnsavedAssetsTracker",
                "UnsavedAssetsLabel",
                "Unsaved Assets",
                "Some assets have pending changes.",
                "",
            ),
            Icon::TraceStatus | Icon::TraceCenter => (
                "InsightsEditor",
                "Trace",
                "Trace",
                "Unreal Insights tracing status.",
                "",
            ),
            Icon::TraceSnapshot => (
                "InsightsEditor",
                "TraceSnapshot",
                "Trace Snapshot",
                "A snapshot of the trace buffer.",
                "",
            ),
            Icon::ZenBackground(_) => (
                "ZenStatusBar",
                "ZenStatusBarName",
                "Zen Server",
                "Local derived data cache service status.",
                "",
            ),
            Icon::Branch => (
                "SourceControlCommands",
                "SourceControlStatus_Error_Off",
                "Revision Control",
                "Revision control connection status.",
                "",
            ),
            Icon::TabClose => (
                "DockTabStack",
                "CloseTab",
                "Close",
                "Close the current tab.",
                "",
            ),
            Icon::UnhideTabWell => (
                "DockTabStack",
                "UnhideTabWellToolTip",
                "Show Tabs",
                "Restore the hidden tab strip.",
                "",
            ),
            Icon::Home => (
                "LevelEditor",
                "HomeTabTitle",
                "Home",
                "Return to the editor home screen.",
                "",
            ),
            Icon::Outliner => (
                "LevelEditor",
                "SceneOutlinerTabTitle",
                "Outliner",
                "Find and select actors in the current world.",
                "",
            ),
            Icon::Details => (
                "LevelEditor",
                "DetailsTabTitle",
                "Details",
                "Inspect and edit the selected objects.",
                "",
            ),
            Icon::Viewports => (
                "LevelViewportTypes",
                "LevelEditorViewport",
                "Viewport 1",
                "Navigate the current level.",
                "",
            ),
            Icon::PropertyLock(_) => (
                "SDetailsView",
                "LockSelectionButton",
                "Lock Selection",
                "Keep this selection in the Details panel.",
                "",
            ),
            Icon::Lock(_) => (
                "FComponentTransformDetails",
                "PreserveScaleRatio",
                "Preserve Scale Ratio",
                "Change all scale axes proportionally.",
                "",
            ),
            Icon::NewFolder => (
                outliner,
                "CreateFolder",
                "Create Folder",
                "Group the selection in a new folder.",
                "",
            ),
            Icon::Filter => (
                outliner,
                "Filters",
                "Filters",
                "Choose which actors appear in the Outliner.",
                "",
            ),
            Icon::Settings if tip.owner == Some(Action::Menu(31)) => (
                outliner,
                "ViewOptions",
                "View Options",
                "Configure the hierarchy and actor visibility filters.",
                "",
            ),
            Icon::Eye | Icon::Hidden if tip.owner != Some(Action::Menu(8)) => (
                "SceneOutlinerGutter",
                "Visibility",
                "Visibility",
                "Show or hide an object in the editor.",
                "",
            ),
            Icon::PackageBadge(_) => (
                "SceneOutlinerActorUnsavedColumn",
                "Unsaved",
                "Unsaved",
                "Identify objects with unsaved changes.",
                "",
            ),
            Icon::Unpinned => (
                "SceneOutlinerPinnedActorColumn",
                "ForceLoad",
                "Force Load",
                "Keep actors loaded outside active partition regions.",
                "",
            ),
            Icon::Box if matches!(tip.owner, Some(Action::Shapes(_))) => (
                "ContentBrowser",
                "BasicShapes",
                "Basic Shapes",
                "Choose a shape to place in the level.",
                "",
            ),
            Icon::History(_) | Icon::BrowserFolder(_) | Icon::TreeArrow(_) | Icon::FolderTile
                if matches!(tip.owner, Some(Action::Path(_) | Action::FolderTile(_))) =>
            {
                let command = match tip.owner {
                    Some(Action::Path(command)) => command,
                    Some(Action::FolderTile(i)) => content_browser::PathAction::Visit(i),
                    _ => return,
                };
                let browser = if self.status_bar.content_open
                    && self
                        .status_bar
                        .overlay(ui.draw.bounds, self.layout.maximized)
                        .is_some_and(|o| !o.content.contains(tip.anchor.min))
                {
                    self.other_browser.as_ref().unwrap_or(&self.browser)
                } else {
                    &self.browser
                };
                if let Some((name, path)) = browser.paths.destination(command) {
                    if let Icon::History(forward) = tip.icon {
                        let (key, fallback) = if forward {
                            ("HistoryForwardTooltipFmt", "Forward to {0}")
                        } else {
                            ("HistoryBackTooltipFmt", "Back to {0}")
                        };
                        let label =
                            FText::by_key("ContentBrowser", key, fallback).replace("{0}", name);
                        tip.paint(ui, &label, path);
                    } else {
                        tip.paint(ui, name, path);
                    }
                }
                return;
            }
            Icon::History(forward) => {
                let label = if forward { "Forward" } else { "Back" };
                let title = FText::by_key("ContentBrowser", label, label);
                tip.paint(ui, title, "");
                return;
            }
            Icon::Search => {
                let name = FText::by_key("SDetailsView", "SearchDetailsHint", "Search");
                let hint = match tip.owner {
                    Some(Action::Search) => self.browser.paths.asset_hint(),
                    Some(Action::Path(_)) => {
                        FText::by_key("ContentBrowser", "SearchPathsHint", "Search Paths")
                            .to_owned()
                    }
                    Some(Action::DetailSearch) => {
                        FText::by_key("LevelEditor", "DetailsTabTitle", "Details").to_owned()
                    }
                    Some(Action::OutlinerSearch) => {
                        FText::by_key("LevelEditor", "SceneOutlinerTabTitle", "Outliner").to_owned()
                    }
                    _ => String::new(),
                };
                tip.paint(ui, name, &hint);
                return;
            }
            Icon::ClearSearch => (
                "SSearchBox",
                "ClearSearch",
                "Clear Search",
                "Remove the current search text.",
                "",
            ),
            Icon::Chevron => (
                "SFilterSearchBox",
                "SearchHistory",
                "Search History",
                "Reuse a previous search.",
                "",
            ),
            Icon::Play | Icon::PlaySimulate if tip.owner == Some(Action::ResumePlaySession) => (
                play,
                "ResumePlaySession",
                "Resume",
                "Continue the paused session.",
                "",
            ),
            Icon::Play if tip.owner == Some(Action::Preview) => (
                "UnrealEd",
                "Preview",
                "Preview",
                "Open a full viewport preview.",
                "Esc",
            ),
            Icon::Arrow => (viewport, "SelectMode", "Select Mode", "Select objects", "Q"),
            Icon::Move => (
                viewport,
                "TranslateMode",
                "Translate Mode",
                "Select and translate objects",
                "W",
            ),
            Icon::Rotate => (
                viewport,
                "RotateMode",
                "Rotate Mode",
                "Select and rotate objects",
                "E",
            ),
            Icon::Scale => (
                viewport,
                "ScaleMode",
                "Scale Mode",
                "Select and scale objects",
                "R",
            ),
            Icon::CoordinateSystem(_) => (
                viewport,
                "CycleTransformGizmoCoordSystem",
                "Coordinate System",
                "Switch between world and local axes",
                "",
            ),
            Icon::SnapSurface(_) => (
                viewport,
                "SurfaceSnapping",
                "Surface Snapping",
                "Snap dragged objects to nearby surfaces.",
                "",
            ),
            Icon::SnapLocation => (
                viewport,
                "LocationGridSnap",
                "Grid Snap",
                "Snap movement to the current grid size.",
                "",
            ),
            Icon::SnapRotation => (
                viewport,
                "RotationGridSnap",
                "Rotation Snap",
                "Rotate objects in fixed angle increments.",
                "",
            ),
            Icon::SnapScale => (
                viewport,
                "ScaleGridSnap",
                "Scale Snap",
                "Resize objects in fixed steps.",
                "",
            ),
            Icon::AlignGrid(_) => (
                viewport,
                "ToggleGridAlignment",
                "Grid Alignment",
                "Align the grid with the chosen transform.",
                "",
            ),
            Icon::MaximizeViewport(_) => (
                viewport,
                "ViewportConfig_ToggleMaximize",
                "Maximize Viewport",
                "Switch between this viewport and the split layout.",
                "",
            ),
            Icon::RealTimeReset | Icon::RealTimeLocked => (
                viewport,
                "ToggleRealTime",
                "Realtime",
                "Update this viewport continuously.",
                "",
            ),
            Icon::PlaySimulate => (
                play,
                "Simulate",
                "Simulate",
                "Run the level with a free editor camera.",
                "Alt+S",
            ),
            Icon::Play => (
                play,
                "PlayInViewport",
                "Selected Viewport",
                "Play this level in the active viewport.",
                "",
            ),
            Icon::SingleFrameAdvance => (
                play,
                "SingleFrameAdvance",
                "Skip",
                "Advance the paused session by one frame.",
                "",
            ),
            Icon::Possess | Icon::Eject => (
                play,
                "PossessEjectPlayer",
                "Possess or Eject Player",
                "Switch between player control and the editor camera.",
                "F8",
            ),
            Icon::Browse => (
                level,
                "BrowseLevel",
                "Browse To Level",
                "Find this level in the Content Browser.",
                "",
            ),
            Icon::Save => (
                "UICommands.GenericCommands",
                "SaveAsset",
                "Save",
                "Save changes to the current asset.",
                "",
            ),
            Icon::Copy => (
                "UICommands.GenericCommands",
                "Duplicate",
                "Duplicate",
                "Create a copy of the selection.",
                "",
            ),
            Icon::Remove => (
                "UICommands.GenericCommands",
                "Delete",
                "Delete",
                "Delete the selected objects.",
                "",
            ),
            Icon::SelectMode => (
                viewport,
                "SelectMode",
                "Select Mode",
                "Choose how to select objects.",
                "",
            ),
            Icon::Pause => (
                play,
                "PausePlaySession",
                "Pause",
                "Pause the running session.",
                "",
            ),
            Icon::Stop => (
                play,
                "StopPlaySession",
                "Stop",
                "End the play session.",
                "Esc",
            ),
            Icon::PlaceActors => (
                main,
                "OpenAddContent",
                "Add",
                "Place actors and add content to the level.",
                "",
            ),
            Icon::Blueprint => (
                main,
                "OpenBlueprint_Label",
                "Blueprints",
                "Create or edit level Blueprints.",
                "",
            ),
            Icon::Cinematic => (
                main,
                "EditCinematics_Label",
                "Cinematics",
                "Open sequences in their editors.",
                "",
            ),
            Icon::QuickRender => (
                main,
                "QuickRender",
                "Quick Render",
                "Render a preview of this level.",
                "",
            ),
            Icon::CameraSpeed | Icon::CameraSpeedReset => (
                bar,
                "CameraSpeedLabel",
                "Camera Speed",
                "Adjust the camera movement speed.",
                "",
            ),
            Icon::Eye => (
                bar,
                "ShowSubmenuLabel",
                "Show",
                "Choose what appears in the viewport.",
                "",
            ),
            Icon::Settings | Icon::Named("LevelEditor.GameSettings") => (
                main,
                "QuickSettingsCombo",
                "Settings",
                "Configure the viewport.",
                "",
            ),
            Icon::Magnet => (
                bar,
                "SnappingLabel",
                "Snapping",
                "Choose the snapping rules for transforms.",
                "",
            ),
            Icon::Scalability => (
                "LevelEditorViewportToolbar",
                "PerformanceAndScalabilityLabel",
                "Performance & Scalability",
                "Configure rendering quality.",
                "",
            ),
            Icon::More if tip.owner == Some(Action::Menu(Self::PLAY_MENU)) => (
                play,
                "PlaySettings",
                "Play Options",
                "Choose how to run the level.",
                "",
            ),
            Icon::More if tip.owner == Some(Action::Menu(11)) => (
                bar,
                "TransformsSubmenuLabel",
                "Transforms",
                "Configure transform tools.",
                "",
            ),
            Icon::More if tip.owner == Some(Action::Menu(29)) => (
                bar,
                "ViewportLayoutLabel",
                "Viewport Layout",
                "Choose a pane layout.",
                "",
            ),
            Icon::More | Icon::ExpandToolbar => (
                main,
                "QuickSettingsCombo",
                "Settings",
                "Show more options.",
                "",
            ),
            Icon::Folder | Icon::ContentBrowser => (
                level,
                "OpenContentBrowser",
                "Content Browser",
                "Browse project assets.",
                "",
            ),
            Icon::Focus => (
                viewport,
                "FocusViewportToSelection",
                "Frame Selected",
                "Focus the camera on the selection.",
                "F",
            ),
            Icon::Reset => (
                bar,
                "ResetView",
                "Reset View",
                "Return to the initial camera position.",
                "",
            ),
            Icon::Add => (
                main,
                "OpenAddContent",
                "Add",
                "Add an actor to the scene.",
                "",
            ),
            Icon::Back | Icon::LevelTab => (
                "LevelEditor",
                "LevelEditor",
                "Level Editor",
                "Return to the current level.",
                "",
            ),
            _ if tip.owner == Some(Action::Menu(7)) => (
                bar,
                "CameraSubmenuLabel",
                "Camera",
                "Choose a camera projection.",
                "",
            ),
            _ if tip.owner == Some(Action::Menu(10)) => (
                bar,
                "ViewModesSubmenuLabel",
                "View Mode",
                "Choose a rendering mode.",
                "",
            ),
            _ => return,
        };
        let name = FText::by_key(ns, key, title);
        let caption = if chord.is_empty() {
            name.to_owned()
        } else {
            format!("{name}   {chord}")
        };
        let description = match tip.icon {
            Icon::Layout => FText::by_key(ns, "DockInLayout_Tooltip", help),
            Icon::TabClose => FText::by_key(ns, "CloseTabTooltip", help),
            Icon::Details => FText::by_key(
                "LevelEditorTabs",
                "LevelEditorSelectionDetailsTooltip",
                help,
            ),
            Icon::Outliner => FText::by_key(
                "LevelEditorTabs",
                "LevelEditorSceneOutlinerTooltipText",
                help,
            ),
            Icon::Lock(_) => FText::by_key(ns, "PreserveScaleRatioToolTip", help),
            Icon::NewFolder => FText::by_key(outliner, "CreateFolderToolTip", help),
            Icon::Unpinned => FText::by_key(ns, "SceneOutlinerForceLoadColumnToolTip", help),
            Icon::Eye | Icon::Hidden if tip.owner != Some(Action::Menu(8)) => {
                FText::by_key(ns, "SceneOutlinerVisibilityToggleTooltip", help)
            }
            Icon::Blueprint => FText::by_key(main, "OpenBlueprint_ToolTip", help),
            Icon::Cinematic => FText::by_key(main, "EditCinematics_Tooltip", help),
            Icon::Magnet => FText::by_key(bar, "SnappingSubmenuTooltip", help),
            Icon::More if tip.owner == Some(Action::Menu(11)) => {
                FText::by_key(bar, "TransformsSubmenuTooltip", help)
            }
            _ => tip
                .owner
                .and_then(Self::viewport_tip)
                .unwrap_or_else(|| FText::by_key(ns, &format!("{key}_ToolTip"), help)),
        };
        tip.paint(
            ui,
            &caption,
            if name == description { "" } else { description },
        );
    }

    const MENU_PADDING: FMargin = FMargin::symmetric(12, 4);
    const APP_PADDING: FMargin = FMargin::symmetric(5, 5);

    /// Measure the application brush and its surrounding title bar margins.
    fn app_extent() -> i32 {
        let app = slate_core::app_style::FAppStyle::brush("AppIcon").map_or(0, |b| b.size);
        app + Self::APP_PADDING.left + Self::APP_PADDING.right
    }

    /// Compute the menu geometry from the physical advances before snapping each boundary.
    fn menu_slots(title: Rect, transform: slate_core::FSlateLayoutTransform) -> Vec<(Rect, f32)> {
        let mut x = (title.min.x + Self::app_extent()) as f32;
        MENUS
            .into_iter()
            .map(|(_, source, ns, key)| {
                let text = FText::localized(ns, key, source);
                let width = transform
                    .text_width(text, FSlateFontInfo::NORMAL)
                    .unwrap_or_default();
                let begin = x;
                x += width + (Self::MENU_PADDING.left + Self::MENU_PADDING.right) as f32;
                let left = begin.round() as i32;
                let right = x.round() as i32;
                (
                    Rect::new(left, title.min.y, right, title.max.y),
                    begin - left as f32,
                )
            })
            .collect()
    }

    /// Lay out the native caption controls and docked level tab.
    pub(super) fn toolbar(&self, ui: &mut Canvas, g: &super::layout::Geometry) {
        let w = ui.draw.bounds.width();
        let right = g.viewport.max.x + 4;
        let project = self.project.is_some();
        let title_bar = if project {
            g.title
        } else {
            Rect::new(0, 0, w, 23)
        };
        ui.hit(
            Rect::new(
                0,
                0,
                w,
                if project {
                    g.major.max.y
                } else {
                    Self::app_extent()
                },
            ),
            Action::DragWindow,
        );
        if let Some(brush) = slate_core::app_style::FAppStyle::brush("AppIcon") {
            let p = Self::APP_PADDING;
            ui.icon(
                title_bar.min.x + p.left + brush.size / 2,
                title_bar.min.y + p.top + brush.size / 2,
                Icon::AppIcon,
                0xffffff,
            );
        }
        let menus = Self::menu_slots(title_bar, ui.transform);
        for ((id, source, ns, key), &(rect, origin)) in MENUS.into_iter().zip(&menus) {
            if rect.max.x > w - 3 * 42 {
                break;
            }
            let label = FText::localized(ns, key, source);
            ui.hit(rect, Action::Menu(id));
            let hover = rect.contains(ui.pointer);
            if self.menu == Some(id) || hover {
                ui.draw.fill(
                    rect,
                    if self.menu == Some(id) {
                        Style::PRIMARY
                    } else {
                        Style::HOVER
                    },
                );
            }
            let start = ui.draw.elements.len();
            ui.label(
                Self::MENU_PADDING.inset(rect),
                label,
                FSlateFontInfo::NORMAL,
                if hover { 0xffffff } else { FG },
            );
            ui.draw.position_elements(start, [origin, 0.]);
        }
        let name = self.project_name().map_or_else(
            || "UE-Rust".to_owned(),
            |project| format!("{} {project}", self.watermark),
        );
        let controls = [
            ("Window.Minimize", Action::Minimize, "—"),
            if self.layout.maximized {
                ("Window.Restore", Action::Maximize, "❐")
            } else {
                ("Window.Maximize", Action::Maximize, "□")
            },
            ("Window.Close", Action::Exit, "×"),
        ];
        let mut button = Slot::auto(42, 23);
        button.vertical = slate_core::layout::Align::Start;
        let mut minimize = button;
        minimize.padding.left = 2;
        let title = SHorizontalBox::on_arrange_children(
            title_bar,
            &[Slot::fill(1), minimize, button, button],
        );
        let mut extension = title[0];
        extension.min.x = menus
            .last()
            .map_or(extension.min.x, |(r, _)| r.max.x)
            .min(extension.max.x);
        let (width, height, _) = ui
            .transform
            .measure(&name, FSlateFontInfo::NORMAL)
            .unwrap_or_default();
        let padding = slate_core::app_style::FAppStyle::PROJECT_BADGE_PADDING;
        let mut badge = Slot::fill(1);
        badge.desired.x = width + padding.left + padding.right;
        badge.horizontal = slate_core::layout::Align::End;
        badge.padding.right = 8 + 2;
        let mut message = Slot::auto(0, 0);
        message.padding = FMargin::symmetric(8, 0);
        let mut plate = SHorizontalBox::on_arrange_children(extension, &[message, badge])[1];
        plate.max.y = plate.min.y + padding.top + height + padding.bottom;
        if plate.width() > 0 {
            if project {
                ui.hit(plate, Action::ProjectBadge);
            }
            let start = ui.draw.elements.len();
            let text = padding.inset(plate);
            let origin = ui
                .transform
                .right_aligned_text(text, &name, FSlateFontInfo::NORMAL);
            ui.label(text, &name, FSlateFontInfo::NORMAL, FG);
            ui.draw.position_elements(start, [origin, 0.]);
        }
        for ((key, cmd, label), &r) in controls.into_iter().zip(&title[1..]) {
            if std::env::var_os("UE_ENGINE_DIR").is_some_and(|s| !s.is_empty())
                && let Some(brush) = slate_core::app_style::FAppStyle::brush(key)
            {
                ui.hit(r, cmd);
                let tint = if r.contains(ui.pointer) { 0xffffff } else { FG };
                ui.draw.elements.push((
                    ui.draw.clip,
                    slate_core::FSlateDrawElement::Brush(r, brush, tint),
                ));
            } else {
                ui.button(r, label, cmd, false);
            }
        }
        type Stack = slate::SDockingTabStack<Panel>;
        let label = self.world.map_name.as_deref().unwrap_or("Untitled");
        if project {
            let leading = Slot::auto(Stack::window_margin_for_chromes().left, 0);
            let mut home = Slot::auto(Stack::UNLABELED_WIDTH, Stack::MAJOR_HEIGHT);
            home.padding.right = Stack::GAP;
            let tabs = SHorizontalBox::on_arrange_children(
                g.major,
                &[
                    leading,
                    home,
                    Slot::auto(Stack::MAJOR_WIDTH, Stack::MAJOR_HEIGHT),
                ],
            );
            Stack::paint_unlabeled(ui, tabs[1], Icon::Home, Action::HomeTab, self.home.active);
            ui.hit(tabs[2], Action::LevelTab);
            if self.home.active {
                ui.tool(
                    tabs[2],
                    Icon::LevelTab,
                    label,
                    Action::LevelTab,
                    false,
                    false,
                );
                return;
            }
            Stack::paint_major(
                ui,
                tabs[2],
                Icon::LevelTab,
                label,
                slate_core::app_style::FAppStyle::LEVEL_EDITOR_ASSET_COLOR,
            );
            ui.draw.fill(g.tools, PANEL);
            if self.session.is_some() {
                self.project_tools(ui, g.tools);
            } else {
                self.tools(ui, g.tools);
            }
            ui.draw.set_clip(ui.draw.bounds);
            return;
        }
        Stack::paint_major(
            ui,
            Rect::new(48, 28, 48 + Stack::MAJOR_WIDTH, 28 + Stack::MAJOR_HEIGHT),
            Icon::LevelTab,
            label,
            slate_core::app_style::FAppStyle::LEVEL_EDITOR_ASSET_COLOR,
        );
        let strip = Rect::new(3, 59, w - 3, 59 + slate::FToolBarStyle::SLIM.row_height());
        ui.draw.fill(strip, PANEL);
        self.tools(ui, strip);
        ui.draw.set_clip(Rect::new(5, 100, right - 4, 138));
        self.viewport_bar(ui, right);
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Expose object creation, editing, and preview actions.
    fn tools(&self, ui: &mut Canvas, rect: Rect) {
        let mut bar = slate::SMultiBoxWidget::new(slate::FToolBarStyle::SLIM, ui.transform);
        let actions: &[(Icon, &str, Action)] = if self.session.is_some() {
            &[
                (Icon::Back, "Return to Level", Action::ReturnToLevel),
                (Icon::Folder, "Content", Action::Drawer),
                (Icon::Focus, "Frame Selected", Action::FrameSelection),
                (Icon::Reset, "Reset View", Action::ResetView),
            ]
        } else {
            &[
                (Icon::Add, "Add", Action::Menu(6)),
                (Icon::Folder, "Content", Action::Drawer),
                (Icon::Copy, "Duplicate", Action::Duplicate),
                (Icon::Remove, "Delete", Action::Remove),
                (Icon::Reset, "Reset View", Action::ResetView),
            ]
        };
        for &(icon, label, action) in actions {
            let menu = matches!(action, Action::Menu(_));
            bar.button(
                Some(icon),
                label,
                Some(action),
                menu,
                menu && self.menu == Some(6),
            );
        }
        bar.divider(true);
        bar.button(
            Some(Icon::Play),
            FText::localized("UnrealEd", "Preview", "Preview"),
            Some(Action::Preview),
            false,
            false,
        );
        bar.divider(true);
        bar.button(
            Some(Icon::Named("LevelEditor.GameSettings")),
            FText::localized("LevelEditorToolBar", "QuickSettingsCombo", "Settings"),
            Some(Action::Menu(9)),
            true,
            self.menu == Some(9),
        );
        bar.paint(ui, rect);
    }

    /// Keep project navigation and viewport commands grouped around the mode switcher.
    fn project_tools(&self, ui: &mut Canvas, rect: Rect) {
        let mut modes = slate::SMultiBoxWidget::new(slate::FToolBarStyle::SLIM, ui.transform);
        modes.button(Some(Icon::Save), "", None, false, false);
        let browse = self
            .world
            .map_package
            .as_ref()
            .filter(|name| !name.starts_with("/Temp/"))
            .map(|_| Action::BrowseLevel);
        modes.button(Some(Icon::Browse), "", browse, false, false);
        modes.divider(false);
        modes.styled_button(
            slate::EToolBarBlock::Mode,
            Some(Icon::SelectMode),
            FText::localized(
                "UICommands.EditorViewportCommands",
                "SelectMode",
                "Select Mode",
            ),
            Some(Action::Menu(5)),
            true,
            false,
        );
        modes.divider(false);
        let mut assets = slate::SMultiBoxWidget::new(slate::FToolBarStyle::SLIM, ui.transform);
        assets.button(Some(Icon::PlaceActors), "", None, true, false);
        assets.button(Some(Icon::Blueprint), "", None, true, false);
        assets.button(Some(Icon::Cinematic), "", None, true, false);
        if self.movie_render_pipeline {
            assets.styled_button(
                slate::EToolBarBlock::WithOptions,
                Some(Icon::QuickRender),
                "",
                None,
                false,
                false,
            );
            assets.styled_button(
                slate::EToolBarBlock::Settings,
                Some(Icon::More),
                "",
                None,
                false,
                false,
            );
        }
        let mut play = slate::SMultiBoxWidget::new(slate::FToolBarStyle::SLIM, ui.transform);
        play.divider(false);
        play.styled_button(
            slate::EToolBarBlock::Start,
            Some(if self.play_state == super::EPlaySessionState::Playing {
                Icon::Pause
            } else if self.simulating
                || (self.play_state == super::EPlaySessionState::Idle && self.simulate_last)
            {
                Icon::PlaySimulate
            } else {
                Icon::Play
            }),
            "",
            Some(match self.play_state {
                super::EPlaySessionState::Playing => Action::PausePlaySession,
                super::EPlaySessionState::Paused | super::EPlaySessionState::Step => {
                    Action::ResumePlaySession
                }
                super::EPlaySessionState::Idle | super::EPlaySessionState::Requested => {
                    self.repeat_play()
                }
            }),
            false,
            false,
        );
        for (icon, action) in [
            (
                Icon::SingleFrameAdvance,
                (self.play_state == super::EPlaySessionState::Paused)
                    .then_some(Action::SingleFrameAdvance),
            ),
            (
                Icon::Stop,
                self.play_state.active().then_some(Action::StopPlaySession),
            ),
            if self.simulating {
                (Icon::Possess, Some(Action::PossessEjectPlayer))
            } else if self.play_state.active() {
                (Icon::Eject, Some(Action::PossessEjectPlayer))
            } else {
                (
                    Icon::PlaySimulate,
                    self.project_file.as_ref().map(|_| Action::Simulate),
                )
            },
        ] {
            play.styled_button(
                slate::EToolBarBlock::Middle,
                Some(icon),
                "",
                action,
                false,
                false,
            );
        }
        play.styled_button(
            slate::EToolBarBlock::EndSettings,
            Some(Icon::More),
            "",
            (!self.play_state.active()).then_some(Action::Menu(Self::PLAY_MENU)),
            false,
            false,
        );
        slate::SMultiBoxWidget::paint_groups(ui, rect, &[modes, assets, play]);
    }

    /// Lay out the snapping command group and expose its individual submenus.
    fn snap_menu(&self, ui: &mut Canvas, origin: slate::SMenuAnchor, menu: usize) {
        let ns = "UnrealEdViewportToolbar";
        let widget = &self.camera.widget;
        let snap = [
            (
                FText::localized(ns, "SurfaceSnapLabel", "Surface"),
                Action::SnapSurface,
                widget.surface.enabled,
                Some(20),
            ),
            (
                FText::localized(ns, "LocationSnapLabel", "Location"),
                Action::Snap(0),
                widget.snapping[0],
                Some(17),
            ),
            (
                FText::localized(ns, "RotationSnapLabel", "Rotation"),
                Action::Snap(1),
                widget.snapping[1],
                Some(18),
            ),
            (
                FText::localized(ns, "ScaleSnapLabel", "Scale"),
                Action::Snap(2),
                widget.snapping[2],
                Some(19),
            ),
            (
                FText::localized(ns, "AlignGridToActorLabel", "Align Grid"),
                Action::ToggleGridAlignment,
                self.camera.alignment.enabled,
                Some(13),
            ),
        ];
        let align = [
            (
                FText::localized(ns, "GridAlignmentLabel", "Grid Alignment"),
                Action::ToggleGridAlignment,
                self.camera.alignment.enabled,
                None,
            ),
            (
                FText::localized(
                    "UICommands.EditorViewportCommands",
                    "AlignGridToActor",
                    "Align Grid to Actor",
                ),
                Action::PickGridActor,
                self.camera.alignment.picking,
                None,
            ),
        ];
        let items = if menu == 13 {
            align.as_slice()
        } else {
            snap.as_slice()
        };
        let entries = items
            .iter()
            .map(|&(label, command, checked, child)| SMenuEntryBlock {
                command,
                label: label.to_owned(),
                submenu: child.map(Action::SubMenu),
                kind: if command == Action::PickGridActor {
                    Entry::Button
                } else {
                    Entry::ToggleButton(checked)
                },
            })
            .collect();
        let title = if menu == 13 {
            FText::localized(ns, "GridAlignStatusLabel", "Status")
        } else {
            FText::localized(ns, "SnappingLabel", "Snapping")
        };
        SMenuEntryBlock::popup(ui, origin, Action::Dismiss, &[(title, entries)]);
    }

    /// Arrange equal-width grid lists using the configured intervals and measured section labels.
    fn grid_popup(&self, ui: &mut Canvas, origin: slate::SMenuAnchor, axis: usize) {
        let ns = "UnrealEdViewportToolbar";
        let labels = [
            FText::localized(ns, "LocationSnapText", "Snap Sizes"),
            FText::localized(ns, "RotationCommonText", "Rotation Increment"),
            FText::localized(ns, "ScaleSnapSizesSectionLabel", "Snap Sizes"),
            FText::localized(ns, "RotationDivisions360DegreesText", "Divisions of 360°"),
        ];
        let columns: &[usize] = match axis {
            0 => &[0],
            1 => &[1, 3],
            _ => &[2],
        };
        let lists: Vec<_> = columns
            .iter()
            .map(|&list| {
                let unit = if axis == 1 { "°" } else { "" };
                let items = self.grids.sizes[list]
                    .iter()
                    .enumerate()
                    .map(|(index, value)| SMenuEntryBlock {
                        label: format!("{value}{unit}"),
                        kind: Entry::RadioButton(
                            self.grids.list(axis) == list && self.grids.indices[axis] == index,
                        ),
                        command: Action::SnapSize(list, index),
                        submenu: None,
                    })
                    .collect();
                (labels[list], items)
            })
            .collect();
        SMenuEntryBlock::popup(ui, origin, Action::Dismiss, &lists);
    }

    /// Reserve a separate toolbar above the scene so widgets never hide picked geometry.
    pub(super) fn project_bar(
        &self,
        ui: &mut Canvas,
        rect: Rect,
        camera: &super::Camera,
        width_remainder: f32,
    ) {
        let mut bar = self.viewport_commands(ui, camera);
        Self::clip_commands(&mut bar, rect.width());
        ui.draw.fill(rect, PANEL);
        bar.paint_width(ui, rect, width_remainder);
    }

    /// Rank the viewport submenus independently of their visual order.
    fn clip_commands(bar: &mut slate::SMultiBoxWidget<Action>, width: i32) -> Vec<(Action, bool)> {
        bar.clip_horizontal(width, Action::Menu(27), |action| match action {
            Action::ToggleMaximize => 1100,
            Action::Menu(9 | 19) => 1000,
            Action::Menu(21) => 900,
            Action::Menu(7 | 8 | 10 | 25) => 800,
            _ => 0,
        })
    }

    /// Build one set of blocks for both the viewport and its overflow menu.
    fn viewport_commands(
        &self,
        ui: &Canvas,
        camera: &super::Camera,
    ) -> slate::SMultiBoxWidget<Action> {
        use super::EWidgetMode as Mode;
        let widget = &camera.widget;
        let mut bar = slate::SMultiBoxWidget::new(slate::FToolBarStyle::VIEWPORT, ui.transform);
        bar.button(
            Some(Icon::SelectMode),
            "",
            Some(Action::Menu(5)),
            true,
            false,
        );
        for (icon, mode) in [
            (Icon::Arrow, Mode::Select),
            (Icon::Move, Mode::Translate),
            (Icon::Rotate, Mode::Rotate),
            (Icon::Scale, Mode::Scale),
        ] {
            bar.button(
                Some(icon),
                "",
                Some(Action::Widget(mode)),
                false,
                widget.mode == mode,
            );
        }
        bar.divider(false);
        bar.button(
            Some(Icon::CoordinateSystem(widget.local)),
            "",
            Some(Action::LocalAxes),
            false,
            widget.local,
        );
        bar.styled_button(
            slate::EToolBarBlock::Settings,
            Some(Icon::More),
            "",
            Some(Action::Menu(11)),
            false,
            false,
        );
        bar.raised_children_space(true);
        bar.button(Some(Icon::Magnet), "", Some(Action::Menu(21)), true, false);
        bar.raised_split(
            Icon::SnapSurface(widget.surface.rotate),
            &widget.surface.offset.to_string(),
            Action::SnapSurface,
            Action::Menu(20),
            widget.surface.enabled,
        );
        for (i, icon) in [Icon::SnapLocation, Icon::SnapRotation, Icon::SnapScale]
            .into_iter()
            .enumerate()
        {
            let suffix = if i == 1 { "°" } else { "" };
            bar.raised_split(
                icon,
                &format!("{}{suffix}", widget.increments[i]),
                Action::Snap(i),
                Action::Menu(17 + i),
                widget.snapping[i],
            );
        }
        bar.divider(false);
        bar.raised_split(
            Icon::AlignGrid(camera.alignment.enabled),
            "",
            Action::ToggleGridAlignment,
            Action::Menu(13),
            camera.alignment.enabled,
        );
        bar.raised_children_space(false);
        bar.divider(true);
        bar.button(
            Some(match camera.projection {
                ELevelViewportType::Perspective => Icon::ViewCamera,
                ELevelViewportType::Top => Icon::ViewTop,
                ELevelViewportType::Bottom => Icon::ViewBottom,
                ELevelViewportType::Front => Icon::ViewFront,
                ELevelViewportType::Back => Icon::ViewBack,
                ELevelViewportType::Left => Icon::ViewLeft,
                ELevelViewportType::Right => Icon::ViewRight,
            }),
            camera.projection.caption(),
            Some(Action::Menu(7)),
            true,
            false,
        );
        if camera.projection == ELevelViewportType::Perspective {
            bar.styled_button(
                slate::EToolBarBlock::Raised,
                Some(Icon::CameraSpeed),
                &Self::camera_speed_label(camera),
                Some(Action::Menu(15)),
                true,
                false,
            );
            if camera.speed.low_speed_warning() {
                bar.styled_button(
                    slate::EToolBarBlock::Warning,
                    Some(Icon::CameraSpeedReset),
                    "",
                    Some(Action::SpeedReset),
                    false,
                    false,
                );
            }
            bar.raised_children_space(false);
        }
        bar.button(
            Some(Self::view_icon(camera)),
            Self::view_label(camera),
            Some(Action::Menu(10)),
            true,
            false,
        );
        bar.button(Some(Icon::Eye), "", Some(Action::Menu(8)), true, false);
        bar.button(
            Some(Icon::Scalability),
            "",
            Some(Action::Menu(25)),
            true,
            false,
        );
        if !camera.realtime && camera.projection == ELevelViewportType::Perspective {
            bar.styled_button(
                slate::EToolBarBlock::Warning,
                Some(if self.realtime_overridden() {
                    Icon::RealTimeLocked
                } else {
                    Icon::RealTimeReset
                }),
                "",
                (!self.realtime_overridden()).then_some(Action::ToggleRealtime),
                false,
                false,
            );
        }
        bar.button(
            Some(Icon::Named("LevelEditor.GameSettings")),
            "",
            Some(Action::Menu(9)),
            true,
            false,
        );
        bar.styled_button(
            slate::EToolBarBlock::ViewportSizing,
            Some(Icon::More),
            "",
            Some(Action::Menu(29)),
            false,
            false,
        );
        if self.panes.config != super::EViewportConfig::OnePane || self.immersive() {
            bar.styled_button(
                slate::EToolBarBlock::MaximizeRestore,
                Some(Icon::MaximizeViewport(!self.panes.split)),
                "",
                Some(Action::ToggleMaximize),
                false,
                !self.panes.split,
            );
        }
        bar
    }

    /// Show finer increments at and below normal flight speed.
    fn camera_speed_label(camera: &super::Camera) -> String {
        let speed = camera.speed.current();
        let precision = if speed > 1. { 1 } else { 3 };
        format!("{speed:.precision$}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }

    /// Preserve command state and the source toolbar order in the overflow list.
    fn overflow_entries(&self, ui: &Canvas) -> Vec<SMenuEntryBlock<Action>> {
        use super::EWidgetMode as Mode;
        let bounds = ui.draw.bounds;
        let width = self.active_pane(bounds.width(), bounds.height()).0.width();
        let mut bar = self.viewport_commands(ui, &self.camera);
        let ns = "UnrealEdViewportToolbar";
        let cmd = "UICommands.EditorViewportCommands";
        let level = "LevelEditorViewportToolbar";
        Self::clip_commands(&mut bar, width)
            .into_iter()
            .filter_map(|(command, on)| {
                let label = match command {
                    Action::Widget(Mode::Select) => {
                        FText::localized(cmd, "SelectMode", "Select Mode")
                    }
                    Action::Widget(Mode::Translate) => {
                        FText::localized(cmd, "TranslateMode", "Translate Mode")
                    }
                    Action::Widget(Mode::Rotate) => {
                        FText::localized(cmd, "RotateMode", "Rotate Mode")
                    }
                    Action::Widget(Mode::Scale) => FText::localized(cmd, "ScaleMode", "Scale Mode"),
                    Action::LocalAxes => FText::localized(
                        cmd,
                        "CycleTransformGizmoCoordSystem",
                        "Cycle Transform Coordinate System",
                    ),
                    Action::SnapSurface => FText::localized(ns, "SurfaceSnapLabel", "Surface"),
                    Action::Snap(0) => FText::localized(ns, "LocationSnapLabel", "Location"),
                    Action::Snap(1) => FText::localized(ns, "RotationSnapLabel", "Rotation"),
                    Action::Snap(2) => FText::localized(ns, "ScaleSnapLabel", "Scale"),
                    Action::Menu(5) => FText::localized("LevelEditorMenu", "SelectMenu", "Select"),
                    Action::Menu(7) => self.camera.projection.caption(),
                    Action::Menu(8) => FText::localized(ns, "ShowSubmenuLabel", "Show"),
                    Action::Menu(9) => FText::localized(level, "SettingsSubmenuLabel", "Settings"),
                    Action::Menu(10) => Self::view_label(&self.camera),
                    Action::Menu(11) => "Geometry",
                    Action::ToggleGridAlignment => {
                        FText::localized(ns, "GridAlignmentLabel", "Grid Alignment")
                    }
                    Action::Menu(13) => FText::localized(ns, "AlignGridToActorLabel", "Align Grid"),
                    Action::Menu(15) => FText::localized(ns, "CameraSpeedLabel", "Camera Speed"),
                    Action::Menu(17) => FText::localized(ns, "LocationSnapText", "Snap Sizes"),
                    Action::Menu(18) => {
                        FText::localized(ns, "RotationCommonText", "Rotation Increment")
                    }
                    Action::Menu(19) => {
                        FText::localized(ns, "ScaleSnapSizesSectionLabel", "Snap Sizes")
                    }
                    Action::Menu(20) => {
                        FText::localized(ns, "SurfaceOffsetLabel", "Surface Offset")
                    }
                    Action::Menu(21) => FText::localized(ns, "SnappingLabel", "Snapping"),
                    Action::Menu(25) => FText::localized(
                        level,
                        "PerformanceAndScalabilityLabel",
                        "Performance & Scalability",
                    ),
                    Action::ToggleMaximize => {
                        FText::localized(cmd, "ToggleMaximize", "Maximize Viewport")
                    }
                    _ => return None,
                };
                let kind = match command {
                    Action::Widget(_) => Entry::RadioButton(on),
                    Action::Snap(_)
                    | Action::SnapSurface
                    | Action::LocalAxes
                    | Action::ToggleGridAlignment => Entry::ToggleButton(on),
                    _ => Entry::Button,
                };
                Some(SMenuEntryBlock {
                    label: label.to_owned(),
                    kind,
                    command,
                    submenu: matches!(command, Action::Menu(_)).then_some(command),
                })
            })
            .collect()
    }

    /// Draw floating controls over the live viewport.
    fn viewport_bar(&self, ui: &mut Canvas, right: i32) {
        let tool = |ui: &mut Canvas, x, w, icon, label: &str, cmd, active| {
            let r = Rect::new(x, 108, x + w, 136);
            ui.draw.rounded(r, PANEL, 5);
            ui.tool(r, icon, label, cmd, active, matches!(cmd, Action::Menu(_)));
        };
        tool(
            ui,
            14,
            129,
            Icon::Camera,
            self.camera.projection.caption(),
            Action::Menu(7),
            self.menu == Some(7),
        );
        tool(
            ui,
            148,
            134,
            Self::view_icon(&self.camera),
            Self::view_label(&self.camera),
            Action::Menu(10),
            self.menu == Some(10),
        );
        tool(
            ui,
            287,
            85,
            Icon::Eye,
            FText::localized("UnrealEdViewportToolbar", "ShowSubmenuLabel", "Show"),
            Action::Menu(8),
            self.menu == Some(8),
        );
        if let Some(partition) = &self.world.partition {
            let mode = self.world.geometry.as_ref().map(|s| s.mode);
            let label = if partition.runtime_bounds {
                "Runtime Bounds"
            } else {
                "Editor Bounds"
            };
            if right >= 685 {
                tool(
                    ui,
                    377,
                    151,
                    Icon::Map,
                    label,
                    Action::SwitchBounds,
                    mode.is_none(),
                );
            }
            if right >= 840 {
                tool(
                    ui,
                    532,
                    156,
                    Icon::Box,
                    "Simple Collision",
                    Action::Collision,
                    mode == Some(EMeshView::Collision),
                );
            }
            if right >= 974 {
                tool(
                    ui,
                    692,
                    128,
                    Icon::Grid,
                    "Source Mesh",
                    Action::SourceMesh,
                    mode == Some(EMeshView::Source),
                );
            }
            if let Some(scene) = &self.world.geometry
                && right >= 1200
            {
                ui.draw.rounded(Rect::new(828, 108, 1038, 136), PANEL, 5);
                ui.draw.text(
                    839,
                    127,
                    format!(
                        "{} meshes  /  {} tris",
                        scene.components.iter().flatten().count(),
                        scene.triangles()
                    ),
                    14,
                    0x8ce0d5,
                );
            }
        }
        if self.camera.projection == ELevelViewportType::Perspective
            && (right >= 1270 || (self.world.partition.is_none() && right >= 610))
        {
            tool(
                ui,
                right - 225,
                94,
                Icon::Camera,
                &Self::camera_speed_label(&self.camera),
                Action::Menu(15),
                self.menu == Some(15),
            );
        }
        if right >= 511 {
            tool(
                ui,
                right - 126,
                72,
                Icon::Grid,
                "Grid",
                Action::Grid,
                self.camera.flags.grid,
            );
            tool(ui, right - 49, 32, Icon::Expand, "", Action::Preview, false);
        }
    }

    /// Arrange the speed entry and its wrapped help text below the camera command.
    fn speed_popup(&self, ui: &mut Canvas, mut anchor: slate::SMenuAnchor) {
        let ns = "UnrealEdViewportToolbar";
        let label = FText::localized(ns, "CameraSpeedWidgetLabel", "Speed");
        let help = FText::localized(
            ns,
            "CameraSpeedSliderDescription",
            "Hold either mouse button and use the scroll wheel to adjust the speed on the fly.",
        );
        let font = FSlateFontInfo::NORMAL;
        let (width, line, _) = ui.transform.measure(label, font).unwrap_or((40, 16, 0));
        let wrap = 260.min((ui.draw.bounds.width() - 32).max(1));
        let lines = slate::FSlateTextBlockLayout::wrap(help, wrap, ui.transform, font);
        let height = slate::FToolBarStyle::VIEWPORT.row_height();
        if anchor.placement == slate::EMenuPlacement::BelowAnchor {
            anchor.placement = slate::EMenuPlacement::ComboBoxRight;
        }
        let panel = anchor.arrange(
            ui.draw.bounds,
            wrap + 32,
            height + 16 + line * lines.len() as i32,
        );
        ui.hit(ui.draw.bounds, Action::Dismiss);
        ui.draw.rounded(panel, Style::DROPDOWN, 4);
        let x = panel.min.x + 24;
        let y = panel.min.y + 4;
        let row = Rect::new(x, y, panel.max.x - 4, y + height);
        let mut entry = Slot::fill(1);
        entry.padding = FMargin::symmetric(4, 0);
        let slots =
            SHorizontalBox::on_arrange_children(row, &[Slot::auto(width + 4, height), entry]);
        ui.label(slots[0], label, font, 0xffffff);
        let field = slots[1];
        ui.draw.rounded(field, Style::INPUT, 3);
        let mut fill = field;
        fill.max.x =
            field.min.x + (self.camera.speed.relative_ui() * field.width() as f32).round() as i32;
        if fill.width() > 0 {
            ui.draw.rounded(fill, Style::PRIMARY, 3);
        }
        let speed = self.camera_speed();
        let digits = [0.1, 1., 10.]
            .iter()
            .filter(|&&limit| speed <= limit)
            .count();
        let value = format!("{speed:.digits$}");
        let value = if digits > 0 {
            value.trim_end_matches('0').trim_end_matches('.')
        } else {
            &value
        };
        ui.label(FMargin::symmetric(4, 0).inset(field), value, font, FG);
        ui.hit(field, Action::SpeedSlider);
        let mut top = row.max.y + 4;
        for text in lines {
            ui.label(
                Rect::new(x, top, panel.max.x - 8, top + line),
                text,
                font,
                slate::MUTED,
            );
            top += line;
        }
    }

    /// Follow the active shading command when drawing either viewport toolbar.
    fn view_icon(camera: &super::Camera) -> Icon {
        match camera.mode {
            Mode::Lit => Icon::Light,
            Mode::BrushWireframe => Icon::Wireframe,
            Mode::Unlit => Icon::Unlit,
            Mode::LightingOnly => Icon::LightingOnly,
            Mode::VisualizeBuffer => Icon::VisualizeBuffer,
        }
    }

    /// Name the active material channel in the collapsed view mode combo.
    fn view_label(camera: &super::Camera) -> &'static str {
        if camera.mode == Mode::VisualizeBuffer {
            camera.buffer.caption()
        } else {
            camera.mode.caption()
        }
    }

    /// Route the native buffer channels to the active camera.
    fn buffer_menu(&self, ui: &mut Canvas, origin: slate::SMenuAnchor) {
        let entries = ue_engine::ESceneTextureId::CHANNELS
            .into_iter()
            .map(|channel| SMenuEntryBlock {
                label: channel.caption().to_owned(),
                command: Action::VisualizeBuffer(channel),
                kind: Entry::RadioButton(
                    self.camera.mode == Mode::VisualizeBuffer && channel == self.camera.buffer,
                ),
                submenu: None,
            })
            .collect();
        SMenuEntryBlock::popup(ui, origin, Action::Dismiss, &[("", entries)]);
    }

    /// Resolve the parent entry for each level below the camera popup.
    pub(super) fn menu_parent(id: usize) -> Option<usize> {
        match id {
            22 | 23 => Some(16),
            24 => Some(23),
            _ => None,
        }
    }

    /// Arrange ancestors first so each child can use its current row as an anchor.
    pub(super) fn paint_submenus(&self, ui: &mut Canvas, id: usize) {
        if let Some(parent) = Self::menu_parent(id) {
            self.paint_submenus(ui, parent);
        }
        self.popup(ui, id);
    }

    /// Offer all mapped slots for recording and only occupied slots for recall or deletion.
    fn bookmark_menu(&self, ui: &mut Canvas, origin: slate::SMenuAnchor, id: usize) {
        let label = |key, source| FText::localized("LevelEditorViewportToolbar", key, source);
        let button = |label: String, command| SMenuEntryBlock {
            label,
            command,
            kind: Entry::Button,
            submenu: matches!(command, Action::SubMenu(_)).then_some(command),
        };
        let mut entries = Vec::new();
        let marks = &self.world.bookmarks;
        if id == 16 {
            if self.camera.projection == ELevelViewportType::Perspective {
                entries.push(button(
                    label("SetBookmarkSubMenu", "Set Bookmark").to_owned(),
                    Action::SubMenu(22),
                ));
            }
            if marks.iter().any(Option::is_some) {
                entries.push(button(
                    label("ManageBookmarksSubMenu", "Manage Bookmarks").to_owned(),
                    Action::SubMenu(23),
                ));
            }
        }
        if id == 23 {
            entries.push(button(
                label("ClearBookmarkSubMenu", "Clear Bookmark").to_owned(),
                Action::SubMenu(24),
            ));
            for (key, source, action) in [
                (
                    "CompactBookmarks",
                    "Compact Bookmarks",
                    Action::CompactBookmarks,
                ),
                (
                    "ClearAllBookmarks",
                    "Clear All Bookmarks",
                    Action::ClearAllBookmarks,
                ),
            ] {
                entries.push(button(
                    FText::localized("UICommands.LevelViewportActions", key, source).to_owned(),
                    action,
                ));
            }
        } else {
            for (i, mark) in marks.iter().enumerate() {
                let action = match id {
                    22 => Action::SetBookmark(i, ui.draw.bounds),
                    _ if mark.is_none() => continue,
                    24 => Action::ClearBookmark(i),
                    _ => Action::JumpBookmark(i),
                };
                entries.push(button(
                    FText::localized("Bookmarks", "Bookmark", "Bookmark {0}")
                        .replace("{0}", &i.to_string()),
                    action,
                ));
            }
        }
        let title = match id {
            22 => label("SetBookmarkSectionName", "Set Bookmark"),
            24 => label("ClearBookmarkSubMenu", "Clear Bookmark"),
            _ => label("ManageBookmarkSectionName", "Manage Bookmarks"),
        };
        SMenuEntryBlock::popup(ui, origin, Action::Dismiss, &[(title, entries)]);
    }

    /// Report the same physical view size and resolution fraction submitted to the renderer.
    fn resolution_summary(&self, ui: &Canvas) -> Vec<SMenuEntryBlock<Action>> {
        use ue_engine::screen_percentage::EScreenPercentageMode as Mode;
        let bounds = ui.draw.bounds;
        let mut view = self.view(bounds.width(), bounds.height());
        view.rect = ui.transform.rect(view.rect);
        self.configure_resolution(&mut view, ui.transform.scale());
        let [x, y] = view.primary_extent();
        let (w, h) = (view.rect.width(), view.rect.height());
        let realtime = self.realtime();
        let index = usize::from(realtime);
        let ns = "UnrealEdViewportToolbar";
        let supported = self.supports_resolution_fraction();
        let manual = self.camera.preview_resolution;
        let percentage = if !supported {
            100.
        } else {
            view.resolution_fraction
                .map_or(view.screen_percentage as f32, |v| 100. * v)
        };
        let (key, fallback) = if !supported {
            (
                "ScreenPercentage_SettingSource_UnsupportedByViewMode",
                "Unsupported by View mode",
            )
        } else if manual {
            (
                "ScreenPercentage_SettingSource_ViewportOverride",
                "Viewport Override",
            )
        } else if self.resolution.preference[index] {
            (
                "ScreenPercentage_SettingSource_EditorPreferences",
                "Editor Preferences",
            )
        } else {
            (
                "ScreenPercentage_SettingSource_ProjectSettigns",
                "Project Settings",
            )
        };
        let source = FText::localized(ns, key, fallback);
        let mode = if manual || !supported {
            Mode::Manual
        } else {
            self.resolution.mode[index]
        };
        let setting = match mode {
            Mode::Manual => FText::localized(ns, "ScreenPercentage_Setting_Manual", "Manual"),
            Mode::BasedOnDPIScale => FText::localized(
                ns,
                "ScreenPercentage_Setting_BasedOnDPIScale",
                "Based on OS's DPI scale",
            ),
            Mode::BasedOnDisplayResolution => FText::localized(
                ns,
                "ScreenPercentage_Setting_BasedOnDisplayResolution",
                "Based on display resolution",
            ),
        };
        let viewport = if realtime {
            FText::localized(
                "UObjectDisplayNames",
                "EViewStatusForScreenPercentage.Desktop",
                "Desktop Rendered",
            )
        } else {
            FText::localized(
                "UObjectDisplayNames",
                "EViewStatusForScreenPercentage.NonRealtime",
                "Non-Realtime",
            )
        };
        [
            FText::localized(
                ns,
                "ScreenPercentageCurrent_Display",
                "Current Screen Percentage: {CurrentScreenPercentage}",
            )
            .replace("{CurrentScreenPercentage}", &format!("{percentage:.1}")),
            FText::localized(
                ns,
                "ScreenPercentageResolutions",
                "Resolution: {ResolutionFromTo}",
            )
            .replace("{ResolutionFromTo}", &format!("{x}x{y} -> {w}x{h}")),
            FText::localized(
                ns,
                "ScreenPercentageActiveViewport",
                "Active Viewport: {ViewportMode}",
            )
            .replace("{ViewportMode}", viewport),
            FText::localized(ns, "ScreenPercentageSetFrom", "Set From: {SettingSource}")
                .replace("{SettingSource}", source),
            FText::localized(ns, "ScreenPercentageSetting", "Setting: {Setting}")
                .replace("{Setting}", setting),
        ]
        .into_iter()
        .map(|label| SMenuEntryBlock {
            label,
            kind: Entry::Summary,
            command: Action::Dismiss,
            submenu: None,
        })
        .collect()
    }

    /// Route drop-down choices through the same editor command handlers.
    pub(super) fn popup(&self, ui: &mut Canvas, n: usize) {
        let nested = self.menu != Some(n);
        let owner = nested.then_some(n);
        let child = self.menu_child(owner);
        ui.begin_menu(owner.map(Action::SubMenu), child.map(Action::SubMenu));
        let anchor = if nested {
            ui.anchor(Action::SubMenu(n))
        } else {
            self.menu_origin.or_else(|| {
                if n == Self::MATERIAL_PICKER {
                    let (_, slot) = self.material_target.as_ref()?;
                    return ui.anchor(Action::PickMaterial(*slot));
                }
                ui.anchor(Action::Menu(
                    if matches!(n, Self::LEVEL_PICKER | Self::ASSET_PICKER) {
                        0
                    } else {
                        n
                    },
                ))
            })
        };
        let Some(origin) = anchor else {
            return;
        };
        let available = ui.draw.bounds.width();
        let left = |width: i32| origin.min.x.min((available - width).max(0));
        let top = origin.max.y;
        let anchor = slate::SMenuAnchor {
            rect: origin,
            placement: if nested {
                slate::EMenuPlacement::MenuRight
            } else {
                slate::EMenuPlacement::BelowAnchor
            },
        };
        if self.command_popup(ui, anchor, n) {
            return;
        }
        if n == Self::BADGE_MENU {
            let Some(project) = self.project_name() else {
                return;
            };
            let label =
                FText::localized("LevelEditor", "ProjectBadgeContextLabel", "Copy {0} ({1})")
                    .replace(
                        "{0}",
                        FText::localized("LevelEditor", "ProjectNameLabel", "Project Name"),
                    )
                    .replace("{1}", project);
            let item = SMenuEntryBlock {
                label,
                command: Action::CopyProjectName,
                kind: Entry::Button,
                submenu: None,
            };
            SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[("", vec![item])]);
            return;
        }
        if n == Self::PLAY_MENU {
            let entry = |key, label, command, kind| SMenuEntryBlock {
                label: FText::localized("UICommands.PlayWorld", key, label).to_owned(),
                command,
                kind,
                submenu: None,
            };
            let modes = vec![
                entry(
                    "PlayInViewport",
                    "Selected Viewport",
                    Action::PlayInViewport,
                    Entry::ToggleButton(!self.simulate_last),
                ),
                entry(
                    "Simulate",
                    "Simulate",
                    Action::Simulate,
                    Entry::ToggleButton(self.simulate_last),
                ),
            ];
            let available = self.has_player_start();
            let mut locations = vec![entry(
                "PlayInCameraLocation",
                "Current Camera Location",
                Action::PlayLocation(true),
                Entry::RadioButton(self.camera_start || !available),
            )];
            if available {
                locations.push(entry(
                    "PlayInDefaultPlayerStart",
                    "Default Player Start",
                    Action::PlayLocation(false),
                    Entry::RadioButton(!self.camera_start),
                ));
            }
            let title = FText::localized(
                "DebuggerCommands",
                "PlayButtonLocationSection",
                "Spawn player at...",
            );
            SMenuEntryBlock::popup(
                ui,
                anchor,
                Action::Dismiss,
                &[("", modes), (title, locations)],
            );
            return;
        }
        if n == 31 {
            let ns = "SSceneOutliner";
            let mut hierarchy: Vec<_> = [
                ("ExpandAll", "Expand All", true),
                ("CollapseAll", "Collapse All", false),
            ]
            .into_iter()
            .map(|(key, label, expanded)| SMenuEntryBlock {
                label: FText::localized(ns, key, label).to_owned(),
                kind: Entry::Button,
                command: Action::ExpandHierarchy(expanded),
                submenu: None,
            })
            .collect();
            hierarchy.push(SMenuEntryBlock {
                label: FText::localized(ns, "ShowHierarchy", "Stack Hierarchy Headers").to_owned(),
                kind: Entry::ToggleButton(self.stack_headers),
                command: Action::StackHierarchy,
                submenu: None,
            });
            hierarchy.push(SMenuEntryBlock {
                label: FText::localized(ns, "ShowHeading", "Show").to_owned(),
                kind: Entry::Heading,
                command: Action::Dismiss,
                submenu: None,
            });
            hierarchy.push(SMenuEntryBlock {
                label: FText::localized(
                    "SceneOutliner_ActorBrowsingMode",
                    "ToggleShowOnlySelected",
                    "Only Selected",
                )
                .to_owned(),
                kind: Entry::ToggleButton(self.selected_only),
                command: Action::SelectedOnly,
                submenu: None,
            });
            SMenuEntryBlock::popup(
                ui,
                anchor,
                Action::Dismiss,
                &[(
                    FText::localized(ns, "HierarchyHeading", "Hierarchy"),
                    hierarchy,
                )],
            );
            return;
        }
        if n == 30 {
            let label = |key, text| FText::localized("DockTabStack", key, text);
            let entry = |key, text, command: Option<Action>| SMenuEntryBlock {
                label: label(key, text).to_owned(),
                kind: if command.is_some() {
                    Entry::Button
                } else {
                    Entry::DisabledButton
                },
                command: command.unwrap_or(Action::Dismiss),
                submenu: None,
            };
            let close = self
                .context_panel
                .map_or(Action::ViewportTab(false), Action::Close);
            let hide = match self.context_panel {
                None => Some(Action::HideViewportTabs(true)),
                Some(tab) => self
                    .layout
                    .tabs
                    .stacks
                    .iter()
                    .any(|s| s.foreground() == Some(tab) && s.can_hide())
                    .then_some(Action::HidePanelTabs(tab, true)),
            };
            let mut entries = vec![entry("CollapseTabWell", "Hide Tabs", hide)];
            let heading = label("TabOptionsHeading", "Options");
            // Directional close commands apply to document and major tabs only.
            entries.extend([
                entry("CloseTab", "Close", Some(close)),
                entry("CloseTabsToTheLeft", "Close Tabs to the Left", None),
                entry("CloseTabsToTheRight", "Close Tabs to the Right", None),
                entry("CloseOtherTabs", "Close Other Tabs", None),
            ]);
            SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[(heading, entries)]);
            return;
        }
        if n == 29 {
            let (key, caption) = if self.panes.split {
                ("MaximizeRestoreLabel_Maximize", "Maximize Viewport")
            } else {
                ("MaximizeRestoreLabel_Restore", "Restore All Viewports")
            };
            use super::EViewportConfig as Config;
            let toolbar = |items: &[(Config, Icon)]| {
                let mut bar = slate::SMultiBoxWidget::new(
                    slate::FToolBarStyle::VIEWPORT_LAYOUT,
                    ui.transform,
                );
                for &(layout, icon) in items {
                    bar.button(
                        Some(icon),
                        "",
                        Some(Action::ViewportConfig(layout)),
                        false,
                        self.panes.config == layout,
                    );
                }
                bar
            };
            let label = |key, caption| FText::localized("LevelEditorViewportToolbar", key, caption);
            let bars = [
                (
                    label("OnePaneConfigHeader", "One Pane"),
                    toolbar(&[(Config::OnePane, Icon::OnePane)]),
                ),
                (
                    label("TwoPaneConfigHeader", "Two Panes"),
                    toolbar(&[
                        (Config::TwoPanesHoriz, Icon::TwoPanesH),
                        (Config::TwoPanesVert, Icon::TwoPanesV),
                    ]),
                ),
                (
                    label("ThreePaneConfigHeader", "Three Panes"),
                    toolbar(&[
                        (Config::ThreePanesLeft, Icon::ThreePanesLeft),
                        (Config::ThreePanesRight, Icon::ThreePanesRight),
                        (Config::ThreePanesTop, Icon::ThreePanesTop),
                        (Config::ThreePanesBottom, Icon::ThreePanesBottom),
                    ]),
                ),
                (
                    label("FourPaneConfigHeader", "Four Panes"),
                    toolbar(&[
                        (Config::FourPanes2x2, Icon::FourPanes2x2),
                        (Config::FourPanesLeft, Icon::FourPanesLeft),
                        (Config::FourPanesRight, Icon::FourPanesRight),
                        (Config::FourPanesTop, Icon::FourPanesTop),
                        (Config::FourPanesBottom, Icon::FourPanesBottom),
                    ]),
                ),
            ];
            let mut entries = vec![
                SMenuEntryBlock {
                    command: Action::Preview,
                    label: FText::localized(
                        "UICommands.LevelViewportActions",
                        "ToggleImmersive",
                        "Immersive View",
                    )
                    .to_owned(),
                    kind: Entry::ToggleButton(self.preview),
                    submenu: None,
                },
                SMenuEntryBlock {
                    command: Action::ToggleMaximize,
                    label: FText::localized("LevelEditorViewportToolbar", key, caption).to_owned(),
                    kind: Entry::ToggleButton(!self.panes.split),
                    submenu: None,
                },
            ];
            if self.panes.config == Config::OnePane && !self.immersive() {
                entries.pop();
            }
            SMenuEntryBlock::popup_with_toolbars(
                ui,
                anchor,
                Action::Dismiss,
                &[("", entries)],
                &bars,
            );
            return;
        }
        if n == 27 {
            let entries = self.overflow_entries(ui);
            if !entries.is_empty() {
                SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[("", entries)]);
            }
            return;
        }
        if n == 33 {
            let ns = "LevelEditorViewportToolbar";
            let mut entries = vec![
                SMenuEntryBlock {
                    label: FText::localized(
                        "UICommands.EditorViewportCommands",
                        "FocusViewportToSelection",
                        "Frame Selected",
                    )
                    .to_owned(),
                    command: Action::FrameSelection,
                    kind: Entry::Button,
                    submenu: None,
                },
                SMenuEntryBlock {
                    label: FText::localized(ns, "OrthographicSectionLabel", "Orthographic")
                        .to_owned(),
                    command: Action::Dismiss,
                    kind: Entry::Heading,
                    submenu: None,
                },
            ];
            for (key, source, command, enabled) in [
                (
                    "LinkOrthographicViewports",
                    "Link Ortho Camera Movement",
                    Action::LinkOrthographicViewports,
                    self.grids.linked_orthographic_viewports,
                ),
                (
                    "OrthoZoomToCursor",
                    "Ortho Zoom to Cursor",
                    Action::OrthoZoomToCursor,
                    self.grids.center_zoom_around_cursor,
                ),
            ] {
                entries.push(SMenuEntryBlock {
                    label: FText::localized("UICommands.LevelEditorActions", key, source)
                        .to_owned(),
                    command,
                    kind: Entry::ToggleButton(enabled),
                    submenu: None,
                });
            }
            let title = FText::localized(ns, "CameraMovementLabel", "Camera Movement");
            SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[(title, entries)]);
            return;
        }
        if n == 7 {
            let mut entries: Vec<_> = ELevelViewportType::VIEWS
                .into_iter()
                .map(|view| SMenuEntryBlock {
                    label: view.caption().to_owned(),
                    command: Action::Projection(view),
                    kind: Entry::RadioButton(view == self.camera.projection),
                    submenu: None,
                })
                .collect();
            entries.push(SMenuEntryBlock {
                label: FText::localized(
                    "LevelEditorViewportToolbar",
                    "CameraMovementSubmenu",
                    "Camera Movement",
                )
                .to_owned(),
                command: Action::SubMenu(33),
                kind: Entry::Button,
                submenu: Some(Action::SubMenu(33)),
            });
            if self.camera.projection == ELevelViewportType::Perspective
                || self.world.bookmarks.iter().any(Option::is_some)
            {
                entries.push(SMenuEntryBlock {
                    label: FText::localized(
                        "LevelEditorViewportToolbar",
                        "BookmarksSubMenu",
                        "Bookmarks",
                    )
                    .to_owned(),
                    command: Action::SubMenu(16),
                    kind: Entry::Button,
                    submenu: Some(Action::SubMenu(16)),
                });
            }
            if self.camera.projection == ELevelViewportType::Perspective {
                entries.push(SMenuEntryBlock {
                    label: FText::localized(
                        "UICommands.LevelViewportActions",
                        "ToggleGameView",
                        "Game View",
                    )
                    .to_owned(),
                    command: Action::GameView,
                    kind: Entry::ToggleButton(self.camera.game_view),
                    submenu: None,
                });
                entries.push(SMenuEntryBlock {
                    label: FText::localized(
                        "LevelEditorViewportToolbar",
                        "FOVAngle",
                        "Field of View",
                    )
                    .to_owned(),
                    kind: Entry::Numeric(self.camera.fov_angle),
                    command: Action::FieldOfView,
                    submenu: None,
                });
            }
            SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[("", entries)]);
            return;
        }
        if n == 26 {
            self.buffer_menu(ui, anchor);
            return;
        }
        if n == 32 {
            let ns = "LevelEditorViewportToolbar";
            let mut entries: Vec<_> = [
                ("ShowAllLabel", "Show All", true),
                ("HideAllLabel", "Hide All", false),
            ]
            .into_iter()
            .map(|(key, label, show)| SMenuEntryBlock {
                label: FText::localized(ns, key, label).to_owned(),
                command: Action::AllSprites(show),
                kind: Entry::Button,
                submenu: None,
            })
            .collect();
            let mut categories = ue_engine::billboard::FSpriteCategory::ALL;
            categories.sort_by_key(|category| category.label());
            entries.extend(categories.map(|category| SMenuEntryBlock {
                label: category.label().to_owned(),
                command: Action::SpriteCategory(category),
                kind: Entry::ToggleButton(self.sprite_category_visible(category)),
                submenu: None,
            }));
            SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[("", entries)]);
            return;
        }
        if n == 8 {
            let flags = self.camera.flags;
            let mut entries = Vec::new();
            if self.session.is_some() {
                for (label, command, mode) in [
                    ("Source Mesh", Action::SourceMesh, EMeshView::Source),
                    ("Simple Collision", Action::Collision, EMeshView::Collision),
                ] {
                    entries.push(SMenuEntryBlock {
                        label: label.to_owned(),
                        command,
                        kind: Entry::RadioButton(
                            self.world.geometry.as_ref().is_some_and(|s| s.mode == mode),
                        ),
                        submenu: None,
                    });
                }
            }
            for (key, label, command, on) in [
                ("CamerasSF", "Cameras", Action::Cameras, flags.cameras),
                ("FogSF", "Fog", Action::Fog, flags.fog),
                ("GridSF", "Grid", Action::Grid, flags.grid),
                (
                    "MeshEdgesSF",
                    "Mesh Edges",
                    Action::MeshEdges,
                    flags.mesh_edges,
                ),
                (
                    "BillboardSpritesSF",
                    "Billboard Sprites",
                    Action::BillboardSprites,
                    flags.billboard_sprites,
                ),
                ("VignetteSF", "Vignette", Action::Vignette, flags.vignette),
            ] {
                entries.push(SMenuEntryBlock {
                    label: FText::localized("UnrealEd", key, label).to_owned(),
                    command,
                    kind: Entry::ToggleButton(on),
                    submenu: None,
                });
            }
            entries.push(SMenuEntryBlock {
                label: FText::localized("LevelEditorViewportToolbar", "ShowSpritesMenu", "Sprites")
                    .to_owned(),
                command: Action::SubMenu(32),
                kind: Entry::Button,
                submenu: Some(Action::SubMenu(32)),
            });
            SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[("", entries)]);
            return;
        }
        if n == 28 {
            let enabled = self.supports_resolution_fraction();
            let active = self.camera.preview_resolution;
            let ns = "UnrealEdViewportToolbar";
            let mut entries = vec![SMenuEntryBlock {
                label: FText::localized(
                    "UICommands.EditorViewportCommands",
                    "ToggleOverrideViewportScreenPercentage",
                    "Custom Override",
                )
                .to_owned(),
                command: Action::ToggleScreenPercentage,
                kind: if enabled {
                    Entry::ToggleButton(active)
                } else {
                    Entry::DisabledToggle(active)
                },
                submenu: None,
            }];
            if enabled && active {
                entries.push(SMenuEntryBlock {
                    label: FText::localized(ns, "ScreenPercentage", "Screen Percentage").to_owned(),
                    command: Action::ScreenPercentage,
                    kind: Entry::Integer(self.camera.screen_percentage.unwrap_or_else(|| {
                        let b = ui.draw.bounds;
                        let rect = ui.transform.rect(self.active_pane(b.width(), b.height()).1);
                        (self.resolution.resolve(
                            [rect.width(), rect.height()],
                            ui.transform.scale(),
                            self.realtime(),
                        ) * 100.)
                            .round() as u32
                    })),
                    submenu: None,
                });
            }
            let title =
                FText::localized(ns, "ScreenPercentage_ViewportOverride", "Viewport Override");
            let mut summary = self.resolution_summary(ui);
            summary.push(SMenuEntryBlock {
                label: title.to_owned(),
                command: Action::Dismiss,
                kind: Entry::Heading,
                submenu: None,
            });
            summary.extend(entries);
            SMenuEntryBlock::popup(
                ui,
                anchor,
                Action::Dismiss,
                &[(FText::localized(ns, "Summary", "Summary"), summary)],
            );
            return;
        }
        if n == 25 {
            let label = FText::localized(
                "UnrealEdViewportToolbar",
                "ToggleRealtimeLabel",
                "Realtime Viewport",
            );
            let entry = SMenuEntryBlock {
                label: label.to_owned(),
                command: Action::ToggleRealtime,
                kind: if self.realtime_overridden() {
                    Entry::DisabledToggle(self.realtime())
                } else {
                    Entry::ToggleButton(self.realtime())
                },
                submenu: None,
            };
            let mut entries = vec![entry];
            if self.realtime_overridden() {
                entries.push(SMenuEntryBlock {
                    label: FText::localized(
                        "UnrealEdViewportToolbar",
                        "DisableRealtimeOverride",
                        "Disable Realtime Override",
                    )
                    .to_owned(),
                    command: Action::DisableRealtimeOverride,
                    kind: Entry::Button,
                    submenu: None,
                });
            }
            entries.push(SMenuEntryBlock {
                label: FText::localized(
                    "UnrealEdViewportToolbar",
                    "ScreenPercentage",
                    "Screen Percentage",
                )
                .to_owned(),
                command: Action::SubMenu(28),
                kind: Entry::Button,
                submenu: Some(Action::SubMenu(28)),
            });
            SMenuEntryBlock::popup(ui, anchor, Action::Dismiss, &[("", entries)]);
            return;
        }
        if n == 21 || n == 13 {
            self.snap_menu(ui, anchor, n);
            return;
        }
        if n == 20 {
            let rotate = FText::localized(
                "UICommands.EditorViewportCommands",
                "RotateToSurfaceNormal",
                "Rotate to Surface Normal",
            );
            let offset = FText::localized(
                "UnrealEdViewportToolbar",
                "SurfaceOffsetLabel",
                "Surface Offset",
            );
            let size = |s: &str| {
                ui.transform
                    .measure(s, FSlateFontInfo::NORMAL)
                    .unwrap_or((0, 16, 0))
            };
            let width = (size(rotate).0 + 47).max(size(offset).0 + 100 + 10);
            let height = slate::FToolBarStyle::VIEWPORT.row_height();
            let panel = anchor.arrange(ui.draw.bounds, width, height * 2 + 8);
            let x = panel.min.x;
            let y = panel.min.y + 4;
            let surface = self.camera.widget.surface;
            ui.hit(if nested { panel } else { ui.draw.bounds }, Action::Dismiss);
            ui.draw.rounded(panel, Style::DROPDOWN, 4);
            SMenuEntryBlock {
                label: rotate.to_owned(),
                command: Action::RotateToNormal,
                kind: Entry::ToggleButton(surface.rotate),
                submenu: None,
            }
            .paint(ui, Rect::new(x + 4, y, x + width - 4, y + height));
            let y = y + height;
            ui.label(
                Rect::new(x + 4, y, x + width - 104, y + height),
                offset,
                FSlateFontInfo::NORMAL,
                FG,
            );
            ui.button(
                Rect::new(x + width - 104, y, x + width - 4, y + height),
                &surface.offset.to_string(),
                Action::SurfaceOffset,
                false,
            );
            return;
        }
        if (17..=19).contains(&n) {
            self.grid_popup(ui, anchor, n - 17);
            return;
        }
        if matches!(n, 16 | 22..=24) {
            self.bookmark_menu(ui, anchor, n);
            return;
        }
        if n == 15 {
            self.speed_popup(ui, anchor);
            return;
        }
        let (x, y) = (left(205), top);
        let items: &[(&str, Action)] = match n {
            1 if self.session.is_some() => &[
                ("Undo    Ctrl+Z", Action::Undo),
                ("Redo    Ctrl+Y", Action::Redo),
                ("Frame Selected", Action::FrameSelection),
                ("Return to Level", Action::ReturnToLevel),
            ],
            4 if self.session.is_some() => &[("Return to Level", Action::ReturnToLevel)],
            1 => &[("Duplicate", Action::Duplicate), ("Delete", Action::Remove)],
            2 if self.project.is_some() => &[
                (
                    FText::localized("LevelEditorTabs", "LevelEditorViewport", "Viewport 1"),
                    Action::ViewportTab(true),
                ),
                ("Content Browser", Action::Tab(Panel::Content)),
                ("Outliner", Action::Tab(Panel::Outliner)),
                ("Details", Action::Tab(Panel::Details)),
                ("Reset Layout", Action::ResetLayout),
            ],
            2 => &[
                ("Content Browser", Action::Tab(Panel::Content)),
                ("Outliner", Action::Tab(Panel::Outliner)),
                ("Details", Action::Tab(Panel::Details)),
                ("Reset Layout", Action::ResetLayout),
            ],
            3 => &[
                ("Reset Camera", Action::ResetView),
                ("Full Viewport", Action::Preview),
            ],
            4 | 6 => &[
                ("Add Cube", Action::Spawn(0)),
                ("Add Column", Action::Spawn(1)),
                ("Add Platform", Action::Spawn(2)),
            ],
            11 => &[
                ("Return to Level", Action::ReturnToLevel),
                ("Switch Bounds", Action::SwitchBounds),
                ("Simple Collision", Action::Collision),
                ("Source Mesh", Action::SourceMesh),
            ],
            12 => &[
                ("Platform Information", Action::PlatformInfo),
                ("Output Log", Action::OutputLog),
            ],
            Self::HELP_MENU => &[
                ("Keyboard Shortcuts", Action::Shortcuts),
                ("Output Log", Action::OutputLog),
            ],
            Self::ACTOR_MENU => &[
                ("Frame Selected", Action::FrameSelection),
                ("Hide Selected", Action::HideSelected),
                ("Show Selected", Action::ShowSelected),
                ("Show Selected Hierarchy", Action::ShowSelectedHierarchy),
                ("Show All", Action::ShowAll),
                ("Duplicate", Action::Duplicate),
                ("Delete", Action::Remove),
            ],
            5 => &[],
            9 => &[
                ("Toggle Panels", Action::Sidebar),
                ("Reset Layout", Action::ResetLayout),
                ("Reset View", Action::ResetView),
            ],
            _ => return,
        };
        ui.hit(ui.draw.bounds, Action::Dismiss);
        let (start, count) = self.actor_menu(ui.draw.bounds.height());
        let rows = if n == 5 { count.max(1) } else { items.len() };
        ui.draw.rounded(
            Rect::new(x - 1, y - 1, x + 206, y + 9 + rows as i32 * 27),
            Style::INPUT,
            6,
        );
        ui.draw.rounded(
            Rect::new(x, y, x + 205, y + 8 + rows as i32 * 27),
            Style::DROPDOWN,
            5,
        );
        let mut add = |i: usize, label: &str, cmd| {
            let label = match cmd {
                Action::Tab(tab) => slate::SDockTab::label(tab).1,
                Action::Duplicate => {
                    FText::localized("UICommands.GenericCommands", "Duplicate", "Duplicate")
                }
                Action::Remove => {
                    FText::localized("UICommands.GenericCommands", "Delete", "Delete")
                }
                Action::MeshEdges => {
                    FText::localized("UnrealEdViewportToolbar", "ViewMenuMeshEdges", "Mesh edges")
                }
                Action::HideSelected => FText::localized(
                    "UICommands.LevelEditorActions",
                    "HideSelected",
                    "Hide Selected",
                ),
                Action::ShowSelected => FText::localized(
                    "UICommands.LevelEditorActions",
                    "ShowSelected",
                    "Show Selected",
                ),
                Action::ShowSelectedHierarchy => FText::localized(
                    "UICommands.LevelEditorActions",
                    "ShowSelectedHierarchy",
                    "Show Selected Hierarchy",
                ),
                Action::ShowAll => {
                    FText::localized("UICommands.LevelEditorActions", "ShowAll", "Show All")
                }
                Action::FrameSelection => FText::localized(
                    "UICommands.EditorViewportCommands",
                    "FocusViewportToSelection",
                    "Frame Selected",
                ),
                Action::OutputLog => {
                    FText::localized("StatusBar", "StatusBar_OutputLogButton", "Output Log")
                }
                _ => label,
            };
            let top = y + 4 + i as i32 * 27;
            ui.button(Rect::new(x + 4, top, x + 201, top + 27), label, cmd, false);
        };
        if n == 5 {
            for (i, a) in self.world.actors.iter().skip(start).take(count).enumerate() {
                add(i, &a.label, Action::Select(i + start));
            }
        } else {
            for (i, (name, cmd)) in items.iter().enumerate() {
                add(i, name, *cmd);
            }
        }
    }

    /// Show the live selection and current viewport representation alongside the console.
    pub(super) fn status(&self, ui: &mut Canvas) {
        let summary = self
            .selected
            .and_then(|i| self.world.actors.get(i))
            .map_or("", |a| a.label.as_str());
        let message = self.error.as_deref().unwrap_or("");
        self.status_bar.paint(
            ui,
            [
                Action::ContentDrawer,
                Action::OutputLog,
                Action::Console,
                Action::ClearCommand,
                Action::PlatformInfo,
                Action::ResizeDrawer,
            ],
            Self::log_commands(),
            (message, summary),
            self.project.as_ref().map(|_| self.unsaved_packages()),
            self.layout.maximized,
        );
    }
}
