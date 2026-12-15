use crate::{FG, SCanvas};
use slate_core::{Color, Rect, style::FStyleColors as Style};

#[derive(Clone, Copy)]
pub enum Icon {
    AppIcon,
    Named(&'static str),
    Layout,
    History(bool),
    BrowserFolder(bool),
    BrowserLock(bool),
    BrowserSort(bool),
    Crumb,
    Import,
    SaveAll,
    Fab,
    AddCircle,
    FolderTile,
    Class(&'static str),
    Asset(&'static str),
    Check,
    TabClose,
    UnhideTabWell,
    Viewports,
    Outliner,
    Details,
    TreeArrow(bool),
    SortDescending(bool),
    NewFolder,
    Hidden,
    Unpinned,
    PackageBadge(bool),
    TraceStatus,
    TraceCenter,
    TraceOutline,
    TraceSnapshot,
    ZenUnavailable,
    ZenBackground(bool),
    ZenIdle,
    ComboArrow,
    Diagnostics,
    OutputLog,
    AssetStatus(bool),
    ContentBrowser,
    Lock(bool),
    PropertyLock(bool),
    Chevron,
    SmallChevron,
    SubMenuIndicator,
    ExpandToolbar,
    SnapSurface(bool),
    SnapLocation,
    SnapRotation,
    SnapScale,
    CameraSpeed,
    CameraSpeedReset,
    PlaceActors,
    ViewCamera,
    CoordinateSystem(bool),
    ViewTop,
    ViewBottom,
    ViewFront,
    ViewBack,
    ViewLeft,
    ViewRight,
    SingleFrameAdvance,
    PlaySimulate,
    SelectMode,
    Save,
    Browse,
    Blueprint,
    Cinematic,
    QuickRender,
    Pause,
    Stop,
    Eject,
    Possess,
    More,
    Rotate,
    Scale,
    World,
    AlignGrid(bool),
    Magnet,
    Filter,
    Branch,
    Monitor,
    Server,
    Scalability,
    RealTimeReset,
    RealTimeLocked,
    Pencil,
    Camera,
    Light,
    Wireframe,
    Unlit,
    LightingOnly,
    VisualizeBuffer,
    Eye,
    Grid,
    TreeFolder(bool),
    Folder,
    Add,
    Remove,
    Copy,
    Back,
    Focus,
    Reset,
    Play,
    MaximizeViewport(bool),
    OnePane,
    TwoPanesH,
    TwoPanesV,
    ThreePanesLeft,
    ThreePanesRight,
    ThreePanesTop,
    ThreePanesBottom,
    FourPanesLeft,
    FourPanesRight,
    FourPanesTop,
    FourPanesBottom,
    FourPanes2x2,
    Expand,
    Search,
    ClearSearch,
    LevelTab,
    Map,
    Box,
    Arrow,
    Move,
    Settings,
    Home,
    Terminal,
}

impl<A: Copy> SCanvas<A> {
    /// Draw a compact button with an optional caption and drop-down arrow.
    pub fn tool(&mut self, r: Rect, icon: Icon, title: &str, action: A, active: bool, menu: bool) {
        let saved = self.draw.clip;
        let mut clip = r;
        clip.clip(saved);
        if clip.width() == 0 || clip.height() == 0 {
            return;
        }
        self.draw.set_clip(clip);
        self.hit(r, action);
        let hover = clip.contains(self.pointer);
        let center = r.min.y + r.height() / 2;
        let x = if title.is_empty() && !menu {
            r.min.x + r.width() / 2
        } else {
            r.min.x + 14
        };
        let mut slot = r;
        if !title.is_empty() || menu {
            slot.max.x = (2 * x - r.min.x).min(r.max.x);
        }
        let over_icon = hover && slot.contains(self.pointer);
        if active || hover {
            let bounds = if over_icon && !active { slot } else { r };
            let fill = match (active, hover) {
                (true, true) => Style::PRIMARY_HOVER,
                (true, _) => Style::PRIMARY,
                _ => Style::HOVER,
            };
            self.draw.rounded(bounds, fill, 4);
        }
        let fg = if hover || active { 0xffffff } else { FG };
        let tint = match icon {
            Icon::Play | Icon::Add => Style::ACCENT_GREEN,
            Icon::BrowserFolder(_) | Icon::Folder => Style::ACCENT_FOLDER,
            Icon::Map => slate_core::app_style::FAppStyle::LEVEL_EDITOR_ASSET_COLOR,
            _ => fg,
        };
        if over_icon {
            if active && slot.width() < r.width() {
                self.draw.rounded(slot, Style::PRIMARY, 4);
            }
            self.hover_icon(slot, icon, tint);
        }
        self.icon(x, center, icon, tint);
        if !title.is_empty() {
            self.label(
                Rect::new(x + 14, r.min.y, r.max.x, r.max.y),
                title,
                slate_core::font::FSlateFontInfo::NORMAL,
                fg,
            );
        }
        if menu {
            self.icon(r.max.x - 10, center, Icon::Chevron, fg);
        }
        self.draw.set_clip(saved);
    }

    /// Resolve the shared Starship brush before DPI-dependent rasterization.
    pub fn icon(&mut self, x: i32, y: i32, icon: Icon, c: Color) {
        self.brush(x, y, icon, c, None);
    }

    /// Allow the active toolbar style to override the brush's desired size.
    pub(super) fn brush(&mut self, x: i32, y: i32, icon: Icon, c: Color, size: Option<i32>) {
        let key = match icon {
            Icon::AppIcon => "AppIcon",
            Icon::Layout => "Icons.Layout",
            Icon::History(false) => "Icons.CircleArrowLeft",
            Icon::History(true) => "Icons.CircleArrowRight",
            Icon::FolderTile => "ContentBrowser.ListViewFolderIcon",
            Icon::BrowserLock(true) => "Icons.Lock",
            Icon::BrowserLock(false) => "Icons.Unlock",
            Icon::BrowserSort(true) => "Icons.SortUp",
            Icon::BrowserSort(false) => "Icons.SortDown",
            Icon::Crumb => "Icons.ChevronRight",
            Icon::Fab => "Fab.Logo",
            Icon::SaveAll => "MainFrame.SaveAll",
            Icon::Import => "Icons.Import",
            Icon::AddCircle => "Icons.PlusCircle",
            Icon::BrowserFolder(true) => "ContentBrowser.AssetTreeFolderOpen",
            Icon::BrowserFolder(false) => "ContentBrowser.AssetTreeFolderClosed",
            Icon::Named(key) | Icon::Class(key) | Icon::Asset(key) => key,
            Icon::Check => "CheckBox.Checked",
            Icon::UnhideTabWell => "Docking.UnhideTabwellButton",
            Icon::Viewports => "LevelEditor.Tabs.Viewports",
            Icon::TabClose => "Docking.Tab.CloseButton",
            Icon::Outliner => "LevelEditor.Tabs.Outliner",
            Icon::Details => "LevelEditor.Tabs.Details",
            Icon::SortDescending(true) => "TableView.Header.SortPrimaryDescending",
            Icon::SortDescending(false) => "TableView.Header.SortPrimaryAscending",
            Icon::TreeArrow(true) => "TreeArrow_Expanded",
            Icon::TreeArrow(false) => "TreeArrow_Collapsed",
            Icon::NewFolder => "SceneOutliner.NewFolderIcon",
            Icon::Hidden => "Icons.Hidden",
            Icon::Unpinned => "Icons.Unpinned",
            Icon::PackageBadge(true) => "Icons.DirtyBadge",
            Icon::PackageBadge(false) => "Icons.SaveableBadge",
            Icon::OutputLog => "Log.TabIcon",
            Icon::AssetStatus(true) => "Assets.Unsaved",
            Icon::AssetStatus(false) => "Assets.AllSaved",
            Icon::TraceStatus => "Icons.Trace.StatusBar",
            Icon::TraceCenter => "ToggleTraceButton.RecordTraceCenter.StatusBar",
            Icon::TraceOutline => "ToggleTraceButton.RecordTraceOutline.StatusBar",
            Icon::TraceSnapshot => "Icons.TraceSnapshot.StatusBar",
            Icon::ZenUnavailable => "Zen.Status.Unavailable",
            Icon::ZenBackground(true) => "Zen.Status.IdleBG",
            Icon::ZenIdle => "Zen.Status.Idle",
            Icon::ZenBackground(false) => "Zen.Status.UnavailableBG",
            Icon::ComboArrow => "SimpleComboButton.DownArrow",
            Icon::Diagnostics => "EditorDiagnostics.StatusBar.Icon",
            Icon::ContentBrowser => "Icons.ContentBrowser",
            Icon::PropertyLock(true) => "PropertyWindow.Locked",
            Icon::PropertyLock(false) => "PropertyWindow.Unlocked",
            Icon::Lock(true) => "Icons.Lock",
            Icon::Lock(false) => "Icons.Unlock",
            Icon::Save => "AssetEditor.SaveAsset",
            Icon::Browse => "SystemWideCommands.FindInContentBrowser",
            Icon::Blueprint => "LevelEditor.CreateBlankBlueprintClass",
            Icon::QuickRender => "MovieRenderPipeline.QuickRender.Icon.CurrentSequenceMode",
            Icon::Cinematic => "LevelEditor.OpenCinematic",
            Icon::Pause => "Icons.Toolbar.Pause",
            Icon::Stop => "Icons.Toolbar.Stop",
            Icon::Eject => "PlayWorld.EjectFromPlayer",
            Icon::Possess => "PlayWorld.PlayPossess",
            Icon::OnePane => "LevelViewport.ViewportConfig_OnePane",
            Icon::TwoPanesH => "LevelViewport.ViewportConfig_TwoPanesH",
            Icon::TwoPanesV => "LevelViewport.ViewportConfig_TwoPanesV",
            Icon::ThreePanesLeft => "LevelViewport.ViewportConfig_ThreePanesLeft",
            Icon::ThreePanesRight => "LevelViewport.ViewportConfig_ThreePanesRight",
            Icon::ThreePanesTop => "LevelViewport.ViewportConfig_ThreePanesTop",
            Icon::ThreePanesBottom => "LevelViewport.ViewportConfig_ThreePanesBottom",
            Icon::FourPanesLeft => "LevelViewport.ViewportConfig_FourPanesLeft",
            Icon::FourPanesRight => "LevelViewport.ViewportConfig_FourPanesRight",
            Icon::FourPanesTop => "LevelViewport.ViewportConfig_FourPanesTop",
            Icon::FourPanesBottom => "LevelViewport.ViewportConfig_FourPanesBottom",
            Icon::FourPanes2x2 => "LevelViewport.ViewportConfig_FourPanes2x2",
            Icon::More => "Icons.Ellipsis",
            Icon::Rotate => "ViewportToolbar.TransformRotate",
            Icon::Scale => "ViewportToolbar.TransformScale",
            Icon::World => "Icons.World",
            Icon::AlignGrid(false) => "ViewportToolbar.AlignGrid",
            Icon::AlignGrid(true) => "ViewportToolbar.AlignGridReset",
            Icon::Magnet => "ViewportToolbar.Snap",
            Icon::Filter => "Icons.Filter",
            Icon::Branch => "RevisionControl.Icon",
            Icon::Monitor => "Icons.Monitor",
            Icon::Server => "Icons.Server",
            Icon::Scalability => "Icons.Scalability",
            Icon::RealTimeReset => "EditorViewport.RealTimeReset",
            Icon::RealTimeLocked => "EditorViewport.ToggleRealTimeLocked",
            Icon::Pencil => "Icons.Edit",
            Icon::Camera => "EditorViewport.Perspective",
            Icon::Wireframe => "EditorViewport.WireframeMode",
            Icon::Unlit => "EditorViewport.UnlitMode",
            Icon::LightingOnly => "EditorViewport.LightingOnlyMode",
            Icon::VisualizeBuffer => "EditorViewport.VisualizeBufferMode",
            Icon::Light => "EditorViewport.LitMode",
            Icon::Eye => "Icons.Visible",
            Icon::Grid => "ViewportToolbar.SetShowGrid",
            Icon::TreeFolder(true) => "SceneOutliner.FolderOpen",
            Icon::TreeFolder(false) => "SceneOutliner.FolderClosed",
            Icon::Folder => "ContentBrowser.AssetTreeFolderClosed",
            Icon::Add => "Icons.Plus",
            Icon::Remove => "Icons.Delete",
            Icon::Copy => "Icons.Copy",
            Icon::Back => "Icons.Back",
            Icon::Focus => "LevelEditor.FrameActor",
            Icon::Reset => "Icons.Refresh",
            Icon::Play => "Icons.Toolbar.Play",
            Icon::MaximizeViewport(false) => "EditorViewportToolBar.Maximize.Normal",
            Icon::MaximizeViewport(true) => "EditorViewportToolBar.Maximize.Checked",
            Icon::Expand => "EditorViewport.Maximize",
            Icon::Search => "Icons.Search",
            Icon::ClearSearch => "SearchBox.ClearImage",
            Icon::LevelTab => "LevelEditor.Tab",
            Icon::Map => "ClassIcon.World",
            Icon::Box => "Icons.Box",
            Icon::Arrow => "ViewportToolbar.TransformSelect",
            Icon::Move => "ViewportToolbar.TransformTranslate",
            Icon::Settings => "Icons.Settings",
            Icon::Home => "HomeScreen.Home",
            Icon::Terminal => "Icons.Console",
            Icon::Chevron => "Icons.ChevronDown",
            Icon::ExpandToolbar => "ViewportToolbar.Expand",
            Icon::SubMenuIndicator => "Menu.SubMenuIndicator",
            Icon::SmallChevron => "ViewportToolbar.DownArrow",
            Icon::SnapSurface(true) => "ViewportToolbar.SurfaceSnapRotateToNormal",
            Icon::SnapSurface(false) => "ViewportToolbar.SurfaceSnap",
            Icon::SnapLocation => "ViewportToolbar.SnapLocation",
            Icon::SnapRotation => "ViewportToolbar.SnapRotation",
            Icon::SnapScale => "ViewportToolbar.SnapScale",
            Icon::CameraSpeedReset => "ViewportToolbar.CameraSpeedReset",
            Icon::CameraSpeed => "ViewportToolbar.CameraSpeed",
            Icon::PlaceActors => "LevelEditor.OpenAddContent.Background",
            Icon::ViewCamera => "ClassIcon.CameraComponent",
            Icon::CoordinateSystem(false) => "EditorViewport.RelativeCoordinateSystem_World",
            Icon::CoordinateSystem(true) => "EditorViewport.RelativeCoordinateSystem_Local",
            Icon::ViewTop => "EditorViewport.Top",
            Icon::ViewBottom => "EditorViewport.Bottom",
            Icon::ViewFront => "EditorViewport.Front",
            Icon::ViewBack => "EditorViewport.Back",
            Icon::ViewLeft => "EditorViewport.Left",
            Icon::ViewRight => "EditorViewport.Right",
            Icon::SingleFrameAdvance => "PlayWorld.SingleFrameAdvance.Small",
            Icon::PlaySimulate => "PlayWorld.PlaySimulate",
            Icon::SelectMode => "LevelEditor.SelectMode",
        };
        if let Some(brush) = slate_core::app_style::FAppStyle::brush(key) {
            let size = size.unwrap_or(brush.size);
            let width = if matches!(icon, Icon::More) { 6 } else { size };
            let bounds = Rect::new(
                x - width / 2,
                y - size / 2,
                x - width / 2 + width,
                y - size / 2 + size,
            );
            self.draw.elements.push((
                self.draw.clip,
                slate_core::FSlateDrawElement::Brush(bounds, brush, c),
            ));
            if matches!(icon, Icon::PlaceActors)
                && let Some(badge) =
                    slate_core::app_style::FAppStyle::brush("LevelEditor.OpenAddContent.Overlay")
            {
                self.draw.elements.push((
                    self.draw.clip,
                    slate_core::FSlateDrawElement::Brush(bounds, badge, Style::ACCENT_GREEN),
                ));
            }
        }
    }
}
