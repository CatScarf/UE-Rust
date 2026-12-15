use super::style_set::{FSlateStyleSet, FSlateVectorImageBrush};
use std::{collections::HashMap, sync::OnceLock};

static ASSET_BRUSHES: OnceLock<HashMap<String, String>> = OnceLock::new();

pub struct FAppStyle;

impl FAppStyle {
    pub const LEVEL_EDITOR_ASSET_COLOR: crate::Color = 0xff9c00;
    pub const PROJECT_BADGE_PADDING: crate::layout::FMargin = crate::layout::FMargin {
        left: 32,
        top: 6,
        right: 32,
        bottom: 7,
    };
    pub const WINDOW_BORDER: crate::layout::FMargin = crate::layout::FMargin::symmetric(3, 3);
    pub const STARSHIP: FSlateStyleSet = FSlateStyleSet {
        brushes: &[
            (
                "MediaAsset.AssetActions.Play.Large",
                "Editor/Slate/Starship/Audio/PlayControlsPlay_16.svg",
                40,
            ),
            (
                "MediaAsset.AssetActions.Stop.Large",
                "Editor/Slate/Starship/Audio/PlayControlsStop_16.svg",
                40,
            ),
            (
                "Animation.Pause",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsPause.svg",
                20,
            ),
            (
                "Animation.Forward",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsPlayForward.svg",
                20,
            ),
            (
                "Animation.Backward",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsPlayReverse.svg",
                20,
            ),
            (
                "Animation.Backward_Step",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsToPrevious.svg",
                20,
            ),
            (
                "Animation.Forward_Step",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsToNext.svg",
                20,
            ),
            (
                "Animation.Backward_End",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsToFront.svg",
                20,
            ),
            (
                "Animation.Forward_End",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsToEnd.svg",
                20,
            ),
            (
                "Animation.Loop.Enabled",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsLooping.svg",
                20,
            ),
            (
                "Animation.Loop.Disabled",
                "Editor/Slate/Sequencer/PlaybackControls/PlayControlsNoLooping.svg",
                20,
            ),
            (
                "Icons.ArrowLeft",
                "Slate/Starship/Common/arrow-left.svg",
                16,
            ),
            (
                "Icons.ArrowRight",
                "Slate/Starship/Common/arrow-right.svg",
                16,
            ),
            ("Icons.ArrowUp", "Slate/Starship/Common/arrow-up.svg", 16),
            (
                "Icons.ArrowDown",
                "Slate/Starship/Common/arrow-down.svg",
                16,
            ),
            ("Icons.Minus", "Slate/Starship/Common/minus.svg", 16),
            (
                "Sequencer.KeyDiamond",
                "Editor/Slate/Sequencer/KeyDiamond.png",
                12,
            ),
            (
                "SkeletonTree.Bone",
                "Editor/Slate/Starship/Animation/Bone.svg",
                16,
            ),
            (
                "StatusBar.DrawerShadow",
                "Slate/Starship/StatusBar/drawer-shadow-bottom.png",
                64,
            ),
            (
                "Icons.CircleArrowLeft",
                "Slate/Starship/Common/circle-arrow-left.svg",
                16,
            ),
            (
                "Icons.CircleArrowRight",
                "Slate/Starship/Common/circle-arrow-right.svg",
                16,
            ),
            (
                "ContentBrowser.AssetTreeFolderOpen",
                "Slate/Starship/Common/folder-open.svg",
                16,
            ),
            (
                "ContentBrowser.ListViewFolderIcon",
                "Editor/Slate/Starship/ContentBrowser/folder.svg",
                64,
            ),
            (
                "ContentBrowser.FolderItem.DropShadow",
                "Editor/Slate/Starship/ContentBrowser/folder-drop-shadow.png",
                256,
            ),
            ("Icons.Layout", "Slate/Starship/Common/Layout.svg", 16),
            (
                "ErrorReporting.Box",
                "Slate/Common/TextBlockHighlightShape.png",
                8,
            ),
            (
                "Docking.Tab.Foreground",
                "Slate/Starship/Docking/DockTab_Foreground.png",
                20,
            ),
            (
                "Docking.UnhideTabwellButton",
                "Slate/Starship/Docking/show-tab-well.svg",
                8,
            ),
            (
                "LevelEditor.Tabs.Viewports",
                "Editor/Slate/Starship/Common/Viewports.svg",
                16,
            ),
            (
                "LevelViewport.ViewportConfig_OnePane",
                "Editor/Slate/Starship/ViewportLayout/Layouts1Pane.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_TwoPanesH",
                "Editor/Slate/Starship/ViewportLayout/Layouts2Panes.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_TwoPanesV",
                "Editor/Slate/Starship/ViewportLayout/Layouts2PanesStacked.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_ThreePanesLeft",
                "Editor/Slate/Starship/ViewportLayout/Layouts3PanesLeft.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_ThreePanesRight",
                "Editor/Slate/Starship/ViewportLayout/Layouts3PanesRight.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_ThreePanesTop",
                "Editor/Slate/Starship/ViewportLayout/Layouts3PanesTop.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_ThreePanesBottom",
                "Editor/Slate/Starship/ViewportLayout/Layouts3PanesBottom.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_FourPanesLeft",
                "Editor/Slate/Starship/ViewportLayout/Layouts4PanesLeft.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_FourPanesRight",
                "Editor/Slate/Starship/ViewportLayout/Layouts4PanesRight.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_FourPanesTop",
                "Editor/Slate/Starship/ViewportLayout/Layouts4PanesTop.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_FourPanesBottom",
                "Editor/Slate/Starship/ViewportLayout/Layouts4PanesBottom.svg",
                37,
            ),
            (
                "LevelViewport.ViewportConfig_FourPanes2x2",
                "Editor/Slate/Starship/ViewportLayout/Layouts4Panes.svg",
                37,
            ),
            (
                "TableView.Header.SortPrimaryAscending",
                "Slate/Starship/CoreWidgets/TableView/sort-up-arrow.svg",
                12,
            ),
            (
                "TableView.Header.SortPrimaryDescending",
                "Slate/Starship/CoreWidgets/TableView/sort-down-arrow.svg",
                12,
            ),
            (
                "ClassIcon.Actor",
                "Editor/Slate/Starship/AssetIcons/Actor_16.svg",
                16,
            ),
            (
                "ClassIcon.CameraActor",
                "Editor/Slate/Starship/AssetIcons/CameraActor_16.svg",
                16,
            ),
            (
                "ClassIcon.CineCameraActor",
                "Editor/Slate/Starship/AssetIcons/CineCameraActor_16.svg",
                16,
            ),
            (
                "ClassIcon.DirectionalLight",
                "Editor/Slate/Starship/AssetIcons/DirectionalLight_16.svg",
                16,
            ),
            (
                "ClassIcon.ExponentialHeightFog",
                "Editor/Slate/Starship/AssetIcons/ExponentialHeightFog_16.svg",
                16,
            ),
            (
                "ClassIcon.PlayerStart",
                "Editor/Slate/Starship/AssetIcons/PlayerStart_16.svg",
                16,
            ),
            (
                "ClassIcon.PointLight",
                "Editor/Slate/Starship/AssetIcons/PointLight_16.svg",
                16,
            ),
            (
                "ClassIcon.PostProcessVolume",
                "Editor/Slate/Starship/AssetIcons/PostProcessVolume_16.svg",
                16,
            ),
            (
                "ClassIcon.RectLight",
                "Editor/Slate/Starship/AssetIcons/RectLight_16.svg",
                16,
            ),
            (
                "ClassIcon.SkyAtmosphere",
                "Editor/Slate/Starship/AssetIcons/SkyAtmosphere_16.svg",
                16,
            ),
            (
                "ClassIcon.SkyLight",
                "Editor/Slate/Starship/AssetIcons/SkyLight_16.svg",
                16,
            ),
            (
                "ClassIcon.SpotLight",
                "Editor/Slate/Starship/AssetIcons/SpotLight_16.svg",
                16,
            ),
            (
                "ClassIcon.StaticMeshComponent",
                "Editor/Slate/Starship/AssetIcons/StaticMesh_16.svg",
                16,
            ),
            (
                "ClassIcon.StaticMeshActor",
                "Editor/Slate/Starship/AssetIcons/StaticMeshActor_16.svg",
                16,
            ),
            (
                "ClassIcon.VolumetricCloud",
                "Editor/Slate/Starship/AssetIcons/VolumetricCloud_16.svg",
                16,
            ),
            (
                "LevelEditor.Tab",
                "Editor/Slate/Starship/AssetIcons/World_16.svg",
                16,
            ),
            ("Log.TabIcon", "Slate/Starship/Common/OutputLog.svg", 16),
            (
                "Assets.AllSaved",
                "Slate/Starship/Common/AllSavedAssets.svg",
                16,
            ),
            (
                "Assets.Unsaved",
                "Slate/Starship/Common/UnsavedAssets.svg",
                16,
            ),
            (
                "CheckBox.Checked",
                "Slate/Starship/CoreWidgets/CheckBox/check.svg",
                16,
            ),
            (
                "Docking.Tab.CloseButton",
                "Slate/Starship/Common/close-small.svg",
                16,
            ),
            (
                "LevelEditor.Tabs.Outliner",
                "Editor/Slate/Starship/Common/WorldOutliner.svg",
                16,
            ),
            (
                "LevelEditor.Tabs.Details",
                "Editor/Slate/Starship/Common/Details.svg",
                16,
            ),
            (
                "TreeArrow_Collapsed_Hovered",
                "Slate/Starship/Common/caret-right.svg",
                16,
            ),
            (
                "TreeArrow_Expanded_Hovered",
                "Slate/Starship/Common/caret-down.svg",
                16,
            ),
            (
                "TreeArrow_Collapsed",
                "Slate/Starship/Common/caret-right.svg",
                16,
            ),
            (
                "TreeArrow_Expanded",
                "Slate/Starship/Common/caret-down.svg",
                16,
            ),
            (
                "Window.Minimize",
                "Slate/Starship/CoreWidgets/Window/minimize.svg",
                42,
            ),
            (
                "Window.Maximize",
                "Slate/Starship/CoreWidgets/Window/maximize.svg",
                42,
            ),
            (
                "Window.Restore",
                "Slate/Starship/CoreWidgets/Window/restore.svg",
                42,
            ),
            (
                "Window.Close",
                "Slate/Starship/CoreWidgets/Window/close.svg",
                42,
            ),
            (
                "SceneOutliner.NewFolderIcon",
                "Slate/Starship/Common/folder-plus.svg",
                16,
            ),
            ("Icons.Hidden", "Slate/Starship/Common/hidden.svg", 16),
            (
                "Icons.Unpinned",
                "Editor/Slate/Starship/Common/Unpinned.svg",
                16,
            ),
            (
                "Icons.DirtyBadge",
                "Editor/Slate/Starship/Common/DirtyBadge.svg",
                12,
            ),
            (
                "Icons.SaveableBadge",
                "Editor/Slate/Starship/Common/FileBadge.svg",
                16,
            ),
            (
                "Icons.Pinned",
                "Editor/Slate/Starship/Common/Pinned.svg",
                16,
            ),
            (
                "Icons.Modified",
                "Slate/Starship/Common/badge-modified.svg",
                16,
            ),
            (
                "Icons.Trace.StatusBar",
                "Plugins/TraceUtilities/Content/Slate/Trace_20.svg",
                16,
            ),
            (
                "Icons.TraceSnapshot.StatusBar",
                "Plugins/TraceUtilities/Content/Slate/TraceSnapshot_20.svg",
                16,
            ),
            (
                "ToggleTraceButton.RecordTraceCenter.StatusBar",
                "Slate/Starship/Insights/TraceTools/RecordTraceCenter.svg",
                16,
            ),
            (
                "ToggleTraceButton.RecordTraceOutline.StatusBar",
                "Slate/Starship/Insights/TraceTools/RecordTraceOutline.svg",
                16,
            ),
            (
                "Zen.Status.IdleBG",
                "Editor/Slate/Starship/DerivedData/DD_RemoteCache_IdleBG.svg",
                16,
            ),
            (
                "Zen.Status.Idle",
                "Editor/Slate/Starship/DerivedData/DD_RemoteCache_Idle.svg",
                16,
            ),
            (
                "Zen.Status.UnavailableBG",
                "Editor/Slate/Starship/Zen/ZenStatusWithBadge_16.svg",
                16,
            ),
            (
                "Zen.Status.Unavailable",
                "Editor/Slate/Starship/Zen/ZenStatusBadge.svg",
                16,
            ),
            (
                "SimpleComboButton.DownArrow",
                "Slate/Starship/CoreWidgets/ComboBox/wide-chevron-down.svg",
                16,
            ),
            (
                "EditorDiagnostics.StatusBar.Icon",
                "Editor/Slate/Starship/Common/Diagnostics_16.svg",
                16,
            ),
            (
                "SystemWideCommands.FindInContentBrowser",
                "Editor/Slate/Starship/Common/ContentBrowser.svg",
                20,
            ),
            (
                "AssetEditor.SaveAsset",
                "Editor/Slate/Starship/Common/SaveCurrent.svg",
                16,
            ),
            (
                "Icons.ContentBrowser",
                "Editor/Slate/Starship/Common/ContentBrowser.svg",
                16,
            ),
            (
                "ViewportToolbar.DownArrow",
                "Editor/Slate/Starship/EditorViewport/small-chevron-down.svg",
                6,
            ),
            ("AppIcon", "Slate/Starship/Common/UELogo.svg", 45),
            (
                "PropertyWindow.Locked",
                "Slate/Starship/Common/lock.svg",
                16,
            ),
            (
                "PropertyWindow.Unlocked",
                "Slate/Starship/Common/lock-unlocked.svg",
                16,
            ),
            ("Icons.Lock", "Slate/Starship/Common/lock.svg", 16),
            (
                "Icons.Unlock",
                "Slate/Starship/Common/lock-unlocked.svg",
                16,
            ),
            (
                "Icons.Save",
                "Editor/Slate/Starship/Common/SaveCurrent.svg",
                16,
            ),
            (
                "Icons.BrowseContent",
                "Editor/Slate/Starship/Common/BrowseContent.svg",
                16,
            ),
            (
                "LevelEditor.CreateBlankBlueprintClass",
                "Editor/Slate/Starship/MainToolbar/blueprints.svg",
                20,
            ),
            (
                "MovieRenderPipeline.QuickRender.Icon.CurrentSequenceMode",
                "Plugins/MovieScene/MovieRenderPipeline/Content/Icons/CurrentSequenceMode_16.svg",
                16,
            ),
            (
                "LevelEditor.OpenCinematic",
                "Editor/Slate/Starship/MainToolbar/cinematics.svg",
                20,
            ),
            (
                "Icons.Toolbar.Pause",
                "Editor/Slate/Starship/MainToolbar/pause.svg",
                20,
            ),
            ("Icons.Toolbar.Stop", "Slate/Starship/Common/stop.svg", 20),
            (
                "PlayWorld.PlayPossess",
                "Editor/Slate/Starship/MainToolbar/PlayPossess_20.svg",
                20,
            ),
            (
                "PlayWorld.EjectFromPlayer",
                "Editor/Slate/Starship/MainToolbar/eject.svg",
                20,
            ),
            (
                "Icons.Ellipsis",
                "Slate/Starship/Common/ellipsis-vertical-narrow.svg",
                16,
            ),
            (
                "ViewportToolbar.TransformRotate",
                "Editor/Slate/Starship/Common/TransformRotate_16.svg",
                16,
            ),
            (
                "ViewportToolbar.TransformScale",
                "Editor/Slate/Starship/Common/TransformScale_16.svg",
                16,
            ),
            (
                "EditorViewport.RelativeCoordinateSystem_World",
                "Editor/Slate/Starship/EditorViewport/globe.svg",
                16,
            ),
            (
                "EditorViewport.RelativeCoordinateSystem_Local",
                "Editor/Slate/Starship/Common/transform-local.svg",
                16,
            ),
            (
                "EditorViewport.Top",
                "Editor/Slate/Starship/Common/ViewTop.svg",
                16,
            ),
            (
                "EditorViewport.Bottom",
                "Editor/Slate/Starship/Common/ViewBottom.svg",
                16,
            ),
            (
                "EditorViewport.Front",
                "Editor/Slate/Starship/Common/ViewFront.svg",
                16,
            ),
            (
                "EditorViewport.Back",
                "Editor/Slate/Starship/Common/ViewBack.svg",
                16,
            ),
            (
                "EditorViewport.Left",
                "Editor/Slate/Starship/Common/ViewLeft.svg",
                16,
            ),
            (
                "EditorViewport.Right",
                "Editor/Slate/Starship/Common/ViewRight.svg",
                16,
            ),
            ("Icons.World", "Editor/Slate/Starship/Common/World.svg", 20),
            (
                "ViewportToolbar.AlignGrid",
                "Editor/Slate/Starship/Common/AlignGrid_16.svg",
                16,
            ),
            (
                "ViewportToolbar.AlignGridReset",
                "Editor/Slate/Starship/Common/AlignGridReset_16.svg",
                16,
            ),
            (
                "ViewportToolbar.Expand",
                "Slate/Starship/Common/chevron-wide-right.svg",
                8,
            ),
            (
                "Menu.SubMenuIndicator",
                "Slate/Starship/Common/chevron-right.svg",
                16,
            ),
            (
                "ViewportToolbar.Snap",
                "Editor/Slate/Starship/Common/Snap_16.svg",
                16,
            ),
            ("Icons.Filter", "Slate/Starship/Common/filter.svg", 16),
            (
                "RevisionControl.Icon",
                "Slate/Starship/SourceControl/Status/RevisionControl.svg",
                16,
            ),
            ("Icons.Monitor", "Slate/Starship/Common/Monitor.svg", 16),
            ("Icons.Server", "Slate/Starship/Common/server.svg", 16),
            (
                "Icons.Scalability",
                "Editor/Slate/Starship/Common/Scalability_16.svg",
                20,
            ),
            (
                "EditorViewport.ToggleRealTimeLocked",
                "Editor/Slate/Starship/Common/RealtimeOff_16.svg",
                16,
            ),
            (
                "EditorViewport.RealTimeReset",
                "Editor/Slate/Starship/Common/RealtimeReset_16.svg",
                16,
            ),
            ("Icons.Edit", "Slate/Starship/Common/edit.svg", 16),
            (
                "EditorViewport.Perspective",
                "Editor/Slate/Starship/Common/ViewPerspective.svg",
                16,
            ),
            (
                "EditorViewport.UnlitMode",
                "Editor/Slate/Starship/Common/UnlitCube.svg",
                16,
            ),
            (
                "EditorViewport.LightingOnlyMode",
                "Editor/Slate/Starship/Common/LightBulb.svg",
                16,
            ),
            (
                "EditorViewport.VisualizeBufferMode",
                "Editor/Slate/Starship/Common/BufferVisualization.svg",
                16,
            ),
            (
                "EditorViewport.LitMode",
                "Editor/Slate/Starship/Common/LitCube.svg",
                16,
            ),
            ("Icons.Visible", "Slate/Starship/Common/visible.svg", 16),
            (
                "ViewportToolbar.SetShowGrid",
                "Editor/Slate/Starship/Common/Grid.svg",
                16,
            ),
            (
                "ContentBrowser.AssetTreeFolderClosed",
                "Slate/Starship/Common/folder-closed.svg",
                16,
            ),
            ("Icons.Star", "Slate/Starship/Common/Favorite.svg", 16),
            (
                "Icons.PropertyMatrix",
                "Editor/Slate/Starship/Common/tool-properties.svg",
                16,
            ),
            (
                "PropertyWindow.DiffersFromDefault",
                "Slate/Starship/Common/ResetToDefault.svg",
                16,
            ),
            ("Fab.Logo", "Plugins/Fab/Resources/FabLogo.svg", 16),
            ("Icons.Import", "Slate/Starship/Common/import.svg", 16),
            (
                "Icons.PlusCircle",
                "Slate/Starship/Common/plus-circle.svg",
                16,
            ),
            ("Icons.SortDown", "Slate/Starship/Common/SortDown.svg", 16),
            ("Icons.SortUp", "Slate/Starship/Common/SortUp.svg", 16),
            (
                "Icons.ChevronRight",
                "Slate/Starship/Common/chevron-right.svg",
                16,
            ),
            (
                "LevelEditor.NewLevel",
                "Editor/Slate/Starship/Common/LevelNew.svg",
                16,
            ),
            (
                "SystemWideCommands.OpenLevel",
                "Editor/Slate/Starship/Common/LevelOpen.svg",
                16,
            ),
            (
                "MainFrame.FavoriteLevels",
                "Editor/Slate/Starship/Common/LevelFavorite.svg",
                16,
            ),
            (
                "SystemWideCommands.SummonOpenAssetDialog",
                "Editor/Slate/Starship/Common/OpenAsset.svg",
                16,
            ),
            (
                "LevelEditor.Save",
                "Editor/Slate/Starship/Common/SaveCurrent.svg",
                16,
            ),
            (
                "LevelEditor.SaveAs",
                "Editor/Slate/Starship/Common/SaveCurrentAs.svg",
                16,
            ),
            (
                "MainFrame.ChooseFilesToSave",
                "Editor/Slate/Starship/Common/SaveChoose.svg",
                16,
            ),
            (
                "LevelEditor.ImportScene",
                "Editor/Slate/Starship/Common/LevelImportInto.svg",
                16,
            ),
            (
                "LevelEditor.ExportAll",
                "Slate/Starship/Common/export.svg",
                16,
            ),
            (
                "LevelEditor.ExportSelected",
                "Editor/Slate/Starship/Common/ExportSelected.svg",
                16,
            ),
            (
                "MainFrame.NewProject",
                "Editor/Slate/Starship/Common/ProjectNew.svg",
                16,
            ),
            (
                "MainFrame.OpenProject",
                "Editor/Slate/Starship/Common/ProjectOpen.svg",
                16,
            ),
            (
                "MainFrame.ZipUpProject",
                "Editor/Slate/Starship/Common/ZipProject.svg",
                16,
            ),
            (
                "MainFrame.OpenCurrentProjectDirectory",
                "Editor/Slate/Starship/Common/BrowseContent.svg",
                16,
            ),
            (
                "MainFrame.RecentProjects",
                "Editor/Slate/Starship/Common/ProjectsRecent.svg",
                16,
            ),
            (
                "MainFrame.Exit",
                "Editor/Slate/Starship/Common/Exit.svg",
                16,
            ),
            (
                "EditorViewport.WireframeMode",
                "Editor/Slate/Starship/Common/BrushWireframe.svg",
                16,
            ),
            (
                "EditorViewport.DetailLightingMode",
                "Editor/Slate/Starship/Common/DetailLighting.svg",
                16,
            ),
            (
                "EditorViewport.ReflectionOverrideMode",
                "Editor/Slate/Starship/Common/Reflections.svg",
                16,
            ),
            (
                "EditorViewport.CollisionPawn",
                "Editor/Slate/Starship/Common/PlayerCollision.svg",
                16,
            ),
            (
                "EditorViewport.CollisionVisibility",
                "Editor/Slate/Starship/Common/VisibilityCollision.svg",
                16,
            ),
            (
                "EditorViewport.QuadOverdrawMode",
                "Editor/Slate/Starship/Common/OptimizationViewmodes.svg",
                16,
            ),
            (
                "EditorViewport.VisualizeNaniteMode",
                "Editor/Slate/Starship/Common/Nanite_16.svg",
                16,
            ),
            (
                "EditorViewport.VisualizeLumenMode",
                "Editor/Slate/Starship/Common/Lumen_16.svg",
                16,
            ),
            (
                "EditorViewport.VisualizeVirtualShadowMapMode",
                "Editor/Slate/Starship/Common/VirtualShadowMap_16.svg",
                16,
            ),
            (
                "EditorViewport.VisualizeActorColorationMode",
                "Editor/Slate/Starship/Common/ActorColoration_16.svg",
                16,
            ),
            (
                "EditorViewport.MeshEdges",
                "Editor/Slate/Starship/Common/MeshEdges_16.svg",
                16,
            ),
            (
                "EditorViewport.GeometryInspectionMode",
                "Editor/Slate/Starship/Common/GeometryInspection_16.svg",
                16,
            ),
            (
                "EditorViewport.LODColorationMode",
                "Editor/Slate/Starship/Common/LODColorization.svg",
                16,
            ),
            (
                "MainFrame.SaveAll",
                "Editor/Slate/Starship/Common/SaveAll.svg",
                16,
            ),
            ("Icons.Plus", "Slate/Starship/Common/plus.svg", 16),
            (
                "Icons.Delete",
                "Slate/Starship/Common/delete-outline.svg",
                16,
            ),
            ("Icons.Copy", "Slate/Starship/Common/Copy.svg", 16),
            ("Icons.Back", "Slate/Starship/Common/arrow-left.svg", 16),
            (
                "LevelEditor.FrameActor",
                "Editor/Slate/Starship/Common/FrameActor.svg",
                16,
            ),
            ("Icons.Refresh", "Slate/Starship/Common/refresh.svg", 16),
            (
                "Icons.Toolbar.Play",
                "Editor/Slate/Starship/Common/play.svg",
                20,
            ),
            (
                "EditorViewportToolBar.Maximize.Normal",
                "Editor/Slate/Starship/EditorViewport/square.svg",
                16,
            ),
            (
                "EditorViewportToolBar.Maximize.Checked",
                "Editor/Slate/Starship/EditorViewport/quad.svg",
                16,
            ),
            (
                "EditorViewport.Maximize",
                "Editor/Slate/Starship/EditorViewport/square.svg",
                16,
            ),
            ("Icons.Search", "Slate/Starship/Common/search.svg", 16),
            (
                "ClassIcon.World",
                "Editor/Slate/Starship/AssetIcons/World_16.svg",
                16,
            ),
            (
                "SceneOutliner.FolderClosed",
                "Slate/Starship/Common/folder-closed.svg",
                16,
            ),
            (
                "SceneOutliner.FolderOpen",
                "Slate/Starship/Common/folder-open.svg",
                16,
            ),
            ("Icons.Box", "Slate/Starship/Common/box-perspective.svg", 16),
            (
                "ViewportToolbar.TransformSelect",
                "Editor/Slate/Starship/Common/TransformSelect_16.svg",
                16,
            ),
            (
                "ViewportToolbar.TransformTranslate",
                "Editor/Slate/Starship/Common/TransformMove_16.svg",
                16,
            ),
            (
                "LevelEditor.GameSettings",
                "Editor/Slate/Starship/MainToolbar/settings.svg",
                20,
            ),
            ("Icons.Settings", "Slate/Starship/Common/settings.svg", 16),
            (
                "HomeScreen.News",
                "Editor/Slate/Starship/HomeScreen/News.svg",
                20,
            ),
            (
                "HomeScreen.Rocket",
                "Editor/Slate/Starship/HomeScreen/Rocket.svg",
                20,
            ),
            (
                "HomeScreen.Archive",
                "Editor/Slate/Starship/HomeScreen/Archive.svg",
                20,
            ),
            (
                "HomeScreen.Forum",
                "Editor/Slate/Starship/HomeScreen/Forum.svg",
                20,
            ),
            (
                "HomeScreen.Documentation",
                "Editor/Slate/Starship/HomeScreen/Documentation.svg",
                20,
            ),
            (
                "HomeScreen.Tutorial",
                "Editor/Slate/Starship/HomeScreen/Tutorial.svg",
                20,
            ),
            (
                "HomeScreen.Roadmap",
                "Editor/Slate/Starship/HomeScreen/Roadmap.svg",
                20,
            ),
            (
                "HomeScreen.ReleaseNotes",
                "Editor/Slate/Starship/HomeScreen/ReleaseNotes.svg",
                20,
            ),
            (
                "HomeScreen.PlusCircle",
                "Editor/Slate/Starship/HomeScreen/PlusCircleEmpty.svg",
                16,
            ),
            (
                "HomeScreen.FolderOpen",
                "Editor/Slate/Starship/HomeScreen/FolderOpen.svg",
                16,
            ),
            (
                "HomeScreen.Home",
                "Editor/Slate/Starship/HomeScreen/Home.svg",
                20,
            ),
            (
                "HomeScreen.UnrealLogo",
                "Editor/Slate/Starship/HomeScreen/UnrealLogo.svg",
                99,
            ),
            ("Icons.Console", "Slate/Starship/Common/Console.svg", 16),
            (
                "NumericEntrySpinBox.NarrowDecorator",
                "Slate/Starship/CoreWidgets/NumericEntryBox/NarrowDecorator.svg",
                16,
            ),
            (
                "SearchBox.ClearImage",
                "Slate/Starship/Common/close.svg",
                16,
            ),
            (
                "Icons.ChevronDown",
                "Slate/Starship/Common/chevron-down.svg",
                16,
            ),
            (
                "ViewportToolbar.SurfaceSnap",
                "Editor/Slate/Starship/Common/SurfaceSnap_16.svg",
                16,
            ),
            (
                "ViewportToolbar.SurfaceSnapRotateToNormal",
                "Editor/Slate/Starship/Common/SurfaceSnapRotateToNormal_16.svg",
                16,
            ),
            (
                "ViewportToolbar.SnapLocation",
                "Editor/Slate/Starship/Common/SnapLocation_16.svg",
                16,
            ),
            (
                "ViewportToolbar.SnapRotation",
                "Editor/Slate/Starship/Common/SnapRotation_16.svg",
                16,
            ),
            (
                "ViewportToolbar.SnapScale",
                "Editor/Slate/Starship/Common/SnapScale_16.svg",
                16,
            ),
            (
                "ViewportToolbar.CameraSpeedReset",
                "Editor/Slate/Starship/Common/CameraSpeedReset_16.svg",
                16,
            ),
            (
                "ViewportToolbar.CameraSpeed",
                "Editor/Slate/Starship/Common/CameraSpeed_16.svg",
                16,
            ),
            (
                "LevelEditor.OpenAddContent.Background",
                "Editor/Slate/Starship/MainToolbar/PlaceActorsBase.svg",
                20,
            ),
            (
                "LevelEditor.OpenAddContent.Overlay",
                "Editor/Slate/Starship/MainToolbar/ToolBadgePlus.svg",
                20,
            ),
            (
                "ClassIcon.CameraComponent",
                "Editor/Slate/Starship/AssetIcons/CameraActor_16.svg",
                16,
            ),
            (
                "PlayWorld.SingleFrameAdvance.Small",
                "Editor/Slate/Starship/MainToolbar/SingleFrameAdvance.svg",
                20,
            ),
            (
                "PlayWorld.PlaySimulate",
                "Editor/Slate/Starship/MainToolbar/PlaySimulate_20.svg",
                20,
            ),
            (
                "LevelEditor.SelectMode",
                "Editor/Slate/Starship/MainToolbar/select.svg",
                20,
            ),
        ],
    };

    /// Index the mounted Starship class artwork once, before the first editor frame.
    pub fn mount_asset_icons() -> Result<usize, String> {
        if let Some(index) = ASSET_BRUSHES.get() {
            return Ok(index.len());
        }
        let Some(engine) = std::env::var_os("UE_ENGINE_DIR").filter(|s| !s.is_empty()) else {
            return Ok(0);
        };
        let folder = "Editor/Slate/Starship/AssetIcons";
        let root = std::path::Path::new(&engine).join("Content").join(folder);
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(format!("Read class brushes in {}: {e}", root.display())),
        };
        let mut index = HashMap::new();
        for entry in entries {
            let file = entry
                .map_err(|e| format!("Enumerate {}: {e}", root.display()))?
                .file_name();
            let Some(file) = file.to_str() else { continue };
            let Some((kind, size)) = file
                .strip_suffix(".svg")
                .and_then(|stem| stem.rsplit_once('_'))
            else {
                continue;
            };
            let path = format!("{folder}/{file}");
            match size {
                "16" => {
                    index.insert(format!("ClassIcon.{kind}"), path.clone());
                    index
                        .entry(format!("ClassThumbnail.{kind}"))
                        .or_insert(path);
                }
                "64" => {
                    index.insert(format!("ClassThumbnail.{kind}"), path);
                }
                _ => {}
            }
        }
        Ok(ASSET_BRUSHES.get_or_init(|| index).len())
    }

    /// Resolve a package type to its mounted class thumbnail with the UObject fallback.
    pub fn thumbnail_key(kind: &str) -> &'static str {
        let name = kind.rsplit('.').next().unwrap_or(kind);
        ASSET_BRUSHES
            .get()
            .and_then(|map| map.get_key_value(&format!("ClassThumbnail.{name}")))
            .map_or("ClassThumbnail.Object", |(key, _)| key.as_str())
    }

    /// Retain the registered key so a class legend can reuse the exact row brush.
    pub fn actor_icon_key(kind: &str) -> &'static str {
        let name = kind.rsplit('.').next().unwrap_or(kind);
        if let Some((key, _)) = ASSET_BRUSHES
            .get()
            .and_then(|map| map.get_key_value(&format!("ClassIcon.{name}")))
        {
            return key;
        }
        Self::STARSHIP
            .brushes
            .iter()
            .find(|(key, _, _)| key.strip_prefix("ClassIcon.") == Some(name))
            .map_or("ClassIcon.Actor", |entry| entry.0)
    }

    /// Resolve the most specific registered actor icon with the base class as fallback.
    pub fn actor_icon(kind: &str) -> Option<FSlateVectorImageBrush> {
        Self::brush(Self::actor_icon_key(kind))
    }

    /// Look up the active Starship brush for a Slate style key.
    pub fn brush(key: &str) -> Option<FSlateVectorImageBrush> {
        let mut brush = Self::STARSHIP.get(key).or_else(|| {
            let path = ASSET_BRUSHES.get()?.get(key)?;
            Some(FSlateVectorImageBrush {
                path,
                size: if key.starts_with("ClassThumbnail.") {
                    64
                } else {
                    16
                },
                tint: [255; 4],
                box_margin: [0; 4],
                raster_margin: None,
            })
        })?;
        if matches!(key, "TreeArrow_Collapsed" | "TreeArrow_Expanded") {
            let [b, g, r, _] = crate::style::FStyleColors::FOREGROUND.to_le_bytes();
            brush.tint = [r, g, b, 255];
        }
        if matches!(
            key,
            "SceneOutliner.FolderOpen" | "SceneOutliner.FolderClosed"
        ) {
            let [b, g, r, _] = crate::style::FStyleColors::ACCENT_FOLDER.to_le_bytes();
            brush.tint = [r, g, b, 255];
        }
        if key == "Zen.Status.Idle" {
            let [b, g, r, _] = crate::style::FStyleColors::SUCCESS.to_le_bytes();
            brush.tint = [r, g, b, 255];
        }
        if key == "Docking.Tab.Foreground" {
            brush.box_margin = [4; 4];
        }
        if key == "ErrorReporting.Box" {
            brush.box_margin = [3; 4];
        }
        if key == "StatusBar.DrawerShadow" {
            brush.box_margin = [10, 20, 10, 0];
            brush.tint = [0, 0, 0, 255];
        }
        if key == "Icons.SaveableBadge" {
            // Convert the linear Starship file badge tint to sRGB and straight alpha.
            let linear = 0.3_f32;
            let channel = ((1.055 * linear.powf(1. / 2.4) - 0.055) * 255.).round() as u8;
            brush.tint = [channel, channel, channel, (linear * 255.).round() as u8];
        }
        Some(brush)
    }
}
