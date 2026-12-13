use super::style_set::{FSlateStyleSet, FSlateVectorImageBrush};
pub struct FAppStyle;

impl FAppStyle {
    pub const WINDOW_BORDER: crate::layout::FMargin = crate::layout::FMargin::symmetric(3, 3);
    pub const STARSHIP: FSlateStyleSet = FSlateStyleSet {
        brushes: &[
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
                "EditorDiagnostics.StatusBar.Icon",
                "Editor/Slate/Starship/Common/Diagnostics_16.svg",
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
            ("Icons.Lock", "Slate/Starship/Common/lock.svg", 16),
            (
                "Icons.Unlock",
                "Slate/Starship/Common/lock-unlocked.svg",
                16,
            ),
            ("Icons.Save", "Slate/Starship/Common/save.svg", 16),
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
                "PlayWorld.Eject",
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
                "ViewportToolbar.Snap",
                "Editor/Slate/Starship/Common/Snap_16.svg",
                16,
            ),
            ("Icons.Filter", "Slate/Starship/Common/filter.svg", 16),
            (
                "SourceControl.Status",
                "Slate/Starship/SourceControl/SourceControl.svg",
                16,
            ),
            ("Icons.Monitor", "Slate/Starship/Common/Monitor.svg", 16),
            ("Icons.Server", "Slate/Starship/Common/server.svg", 16),
            ("Insights.Timer", "Slate/Starship/Insights/Timer.svg", 16),
            ("Icons.Edit", "Slate/Starship/Common/edit.svg", 16),
            (
                "EditorViewport.Perspective",
                "Editor/Slate/Starship/Common/ViewPerspective.svg",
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
                "Editor/Slate/Starship/ContentBrowser/folder.svg",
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
            ("Icons.Layout", "Slate/Starship/Common/Layout.svg", 16),
            (
                "EditorViewport.Maximize",
                "Editor/Slate/Starship/EditorViewport/square.svg",
                16,
            ),
            ("Icons.Search", "Slate/Starship/Common/search.svg", 16),
            ("ClassIcon.World", "Slate/Starship/Common/world.svg", 16),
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
            ("Icons.Settings", "Slate/Starship/Common/settings.svg", 16),
            ("Icons.Home", "Editor/Slate/Starship/Common/Home.svg", 16),
            ("Icons.Console", "Slate/Starship/Common/Console.svg", 16),
            (
                "Icons.ChevronDown",
                "Slate/Starship/Common/chevron-down.svg",
                8,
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

    /// Look up the active Starship brush for a Slate style key.
    pub fn brush(key: &str) -> Option<FSlateVectorImageBrush> {
        Self::STARSHIP.get(key)
    }
}
