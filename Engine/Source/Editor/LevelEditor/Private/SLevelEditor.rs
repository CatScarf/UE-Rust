#[path = "../../UnrealEd/Private/EditorAudio.rs"]
mod audio;
#[path = "LevelEditorContentBrowser.rs"]
mod browser;
#[path = "LevelEditor.rs"]
mod layout;
pub use content_browser::{AssetSort, BrowserAction, BrowserMenu, PathAction};
pub use layout::{EViewportConfig, Panel};
pub use skeleton_editor::EPersonaAction;
#[path = "SActorDetails.rs"]
mod actor_details;
pub use property_editor::{EDetailAction, EDetailCategory, EDetailMenu, EPropertySection};
pub use scene_outliner::EOutlinerColumn;
#[path = "../../UnrealEd/Private/Subsystems/GridAlignmentSubsystem.rs"]
mod grid_alignment;
#[path = "LevelEditorMenu.rs"]
mod level_menu;
#[path = "LevelEditorToolBar.rs"]
mod toolbar;
#[path = "../../UnrealEd/Private/EditorTransaction.rs"]
mod transaction;
pub use transaction::{EMaterialTarget, UTransBuffer};
#[path = "LevelEditorViewport.rs"]
mod material_drop;
pub use material_drop::FAssetDragDropOp;
#[path = "SLevelViewport.rs"]
mod viewport;
#[path = "../../UnrealEd/Classes/Settings/LevelEditorViewportSettings.rs"]
mod viewport_settings;
#[path = "../../UnrealEd/Private/UnrealWidget.rs"]
mod widget;
pub use viewport_settings::ULevelEditorViewportSettings;
pub use widget::EWidgetMode;

pub use scene_outliner::Item;
use slate::{BACKGROUND, SCanvas};
use slate_core::{Point, Rect};
use std::time::{Duration, Instant};
use ue_engine::{UWorld, mesh::EMeshView};
use viewport::Camera;
pub use viewport::ELevelViewportType;

pub use main_frame::{EHomeAction, EHomeSection, SHomeScreen};
pub use status_bar::{ELogAction, ELogMenu, ELogStyle, FOutputDevice};
pub type Canvas = SCanvas<Action>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EPlaySessionState {
    #[default]
    Idle,
    Requested,
    Playing,
    Paused,
    Step,
}

impl EPlaySessionState {
    /// Report whether the game client owns the active viewport.
    pub fn active(self) -> bool {
        matches!(self, Self::Playing | Self::Paused | Self::Step)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    HomeTab,
    Home(EHomeAction),
    LevelTab,
    OpenRecent(usize),
    Undo,
    Redo,
    StatUnit,
    PlatformInfo,
    Shortcuts,
    SelectNone,
    NextActor,
    PreviousActor,
    CreateFolder,
    SelectFolder([u32; 4]),
    Branch(scene_outliner::Item),
    BranchVisibility(scene_outliner::Item),
    ToggleSelectedHierarchyVisibility,
    ShowSelectedHierarchy,
    ShowAll,
    HideSelected,
    ShowSelected,
    OutputLog,
    Log(ELogAction),
    LogConsole,
    Console,
    ClearCommand,
    CompleteCommand(&'static str),
    ClearLog,
    Texture(slate_core::EImageChannel),
    Persona(skeleton_editor::EPersonaAction),
    Material(material_editor::MaterialAction),
    Path(content_browser::PathAction),
    Search,
    ClearSearch,
    DetailSearch,
    LockDetails,
    ActorName,
    OutlinerName,
    EditNumber(usize, usize),
    ClearDetailSearch,
    OutlinerSearch,
    ClearOutliner,
    OutlinerHistory,
    RecallOutliner(usize),
    Collapse,
    DrawableOnly,
    SelectedOnly,
    StackHierarchy,
    ExpandHierarchy(bool),
    Tab(Panel),
    Close(Panel),
    Resize(usize),
    ResizeColumn([i32; 2]),
    ResetLayout,
    Select(usize),
    Toggle(usize),
    Spawn(usize),
    Remove,
    Duplicate,
    Move(usize, i32),
    Axis(usize),
    Scrub(usize, usize),
    ScrollBar(Panel),
    SortOutliner(EOutlinerColumn),
    DetailCategory(EDetailCategory),
    Detail(EDetailAction),
    Mobility(ue_engine::scene_component::EComponentMobility),
    ToggleComponentTree,
    PreserveScaleRatio,
    Drawer,
    ContentDrawer,
    DrawerSurface,
    ResizeDrawer,
    DockInLayout,
    ResetView,
    Grid,
    GameView,
    LinkOrthographicViewports,
    OrthoZoomToCursor,
    ToggleRealtime,
    DisableRealtimeOverride,
    ToggleScreenPercentage,
    ScreenPercentage,
    Fog,
    Vignette,
    BillboardSprites,
    Cameras,
    SpriteCategory(ue_engine::billboard::FSpriteCategory),
    AllSprites(bool),
    ViewMode(ue_engine::EViewModeIndex),
    VisualizeBuffer(ue_engine::ESceneTextureId),
    Widget(EWidgetMode),
    LocalAxes,
    ToggleGridAlignment,
    PickGridActor,
    SnapSurface,
    RotateToNormal,
    SurfaceOffset,
    FieldOfView,
    ScreenDrag,
    Snap(usize),
    SnapSize(usize, usize),
    GameExposure,
    SetBookmark(usize, Rect),
    JumpBookmark(usize),
    ClearBookmark(usize),
    CompactBookmarks,
    ClearAllBookmarks,
    SpeedSlider,
    SpeedReset,
    ExposureStep(i8),
    MeshEdges,
    Orbit,
    Projection(ELevelViewportType),
    Menu(usize),
    MenuSearch,
    ClearMenuSearch,
    FavoriteLevel(usize),
    ProjectDirectory,
    SubMenu(usize),
    Dismiss,
    Exit,
    Sidebar,
    ViewportConfig(EViewportConfig),
    ViewportTab(bool),
    HideViewportTabs(bool),
    HidePanelTabs(Panel, bool),
    ToggleMaximize,
    New,
    Preview,
    PlayInViewport,
    PlayLocation(bool),
    Simulate,
    PossessEjectPlayer,
    PausePlaySession,
    ResumePlaySession,
    StopPlaySession,
    SingleFrameAdvance,
    Maximize,
    Minimize,
    ProjectBadge,
    CopyProjectName,
    DragWindow,
    ReturnToLevel,
    SourceMesh,
    Collision,
    SwitchBounds,
    FrameSelection,
    BrowseLevel,
    Asset(usize),
    PreviewSound(usize),
    FolderTile(usize),
    Browser(BrowserAction),
    PropertyAsset(usize),
    PickMaterial(usize),
    ResetMaterial(usize),
    AssignMaterial(usize),
    Shapes(bool),
}

#[derive(Default)]
struct ActorSelection {
    folder: Option<[u32; 4]>,
    earlier: Vec<usize>,
    anchor: Option<usize>,
}

struct EditingSession {
    transactions: transaction::UTransBuffer,
    world: UWorld,
    camera: Camera,
    panes: layout::FAssetEditorViewportLayout,
    selected: Option<usize>,
    selection: ActorSelection,
    scroll: scene_outliner::FOutlinerScroll,
}

#[derive(Default, Clone)]
struct FContentBrowserState {
    config: content_browser::FContentBrowserConfig,
    view: content_browser::SAssetView,
    offset: i32,
    synced_asset: Option<usize>,
    shapes: bool,
    paths: content_browser::SPathView,
    folder: Option<usize>,
    filtered: Vec<content_browser::FAssetViewItem>,
    search: slate::SSearchBox,
}

pub struct SLevelEditor {
    pub wireframe_supported: bool,
    movie_render_pipeline: bool,
    label_share: f32,
    hierarchy: scene_outliner::FActorHierarchy,
    pub unit_stats: ue_engine::client::FStatUnitData,
    pub dump_gpu: Option<std::path::PathBuf>,
    status_bar: status_bar::SStatusBar,
    sound: audio::FPreviewAudioComponent,
    texture: Option<texture_editor::STextureEditorViewport>,
    skeleton: Option<skeleton_editor::FSkeletonEditor>,
    material: Option<material_editor::FMaterialInstanceEditor>,
    session: Option<EditingSession>,
    detail_offset: i32,
    locked_details: Vec<usize>,
    name_edit: slate::SInlineEditableTextBlock,
    rename_targets: Vec<usize>,
    rename_row: Option<Item>,
    component_tree_collapsed: bool,
    details_config: property_editor::FDetailsViewConfig,
    detail_expansion: property_editor::FDetailExpansion,
    preserve_scale_ratio: bool,
    pub numeric: slate::SSpinBox,
    numeric_target: Option<(Vec<usize>, usize, usize)>,
    spin: Option<(ue_core::transform::FTransform, f64)>,
    transactions: transaction::UTransBuffer,
    error: Option<String>,
    pub world: UWorld,
    pub selected: Option<usize>,
    selection: ActorSelection,
    camera: Camera,
    panes: layout::FAssetEditorViewportLayout,
    near_clip_plane: f32,
    post_process: ue_engine::FPostProcessSettings,
    layout: layout::LevelLayout,
    layout_store: Option<(
        slate::layout_service::FLayoutSaveRestore,
        std::path::PathBuf,
    )>,
    layout_dirty: bool,
    menu: Option<usize>,
    menu_origin: Option<Rect>,
    context_panel: Option<Panel>,
    submenu: Option<usize>,
    pub show_tooltips: bool,
    menu_focus: Option<Action>,
    menu_search: slate::SSearchBox,
    menu_start: usize,
    material_target: Option<(Vec<usize>, usize)>,
    favorite_levels: std::collections::BTreeSet<String>,
    pub exit_requested: bool,
    menu_hover: Option<(Option<Action>, Action)>,
    menu_opened: Vec<(usize, Instant)>,
    menu_pending: Option<(Instant, Option<usize>)>,
    actor_menu_start: usize,
    pub preview: bool,
    pub play_state: EPlaySessionState,
    pub simulating: bool,
    simulate_last: bool,
    camera_start: bool,
    pub game_gets_mouse_control: bool,
    saved_editor_camera: Option<Box<Camera>>,
    pub play_camera: Option<ue_engine::FLevelViewportInfo>,
    pub project_file: Option<std::path::PathBuf>,
    scroll: scene_outliner::FOutlinerScroll,
    pub backend: String,
    pub home: main_frame::SHomeScreen,
    project: Option<String>,
    watermark: String,
    settings: Option<std::path::PathBuf>,
    resolution: ue_engine::screen_percentage::FStaticResolutionFractionHeuristic,
    remote_realtime_override: bool,
    grids: ULevelEditorViewportSettings,
    mounts: Option<game_project_generation::UTemplateProjectDefs>,
    default_surface: Option<String>,
    registry: asset_registry::FAssetRegistry,
    package_indices: std::collections::HashMap<String, usize>,
    asset: Option<usize>,
    browser: FContentBrowserState,
    other_browser: Option<FContentBrowserState>,
    detail_search: slate::SSearchBox,
    filtered_expansion: property_editor::FDetailExpansion,
    actor_search: scene_outliner::SFilterSearchBox,
    collapsed: bool,
    drawable_only: bool,
    selected_only: bool,
    stack_headers: bool,
}

impl SLevelEditor {
    /// Open a new editable scene with the content drawer visible.
    pub fn new(backend: String) -> Self {
        Self {
            movie_render_pipeline: false,
            label_share: 5.0 / 7.0,
            hierarchy: Default::default(),
            unit_stats: Default::default(),
            dump_gpu: None,
            status_bar: Default::default(),
            sound: Default::default(),
            texture: None,
            skeleton: None,
            material: None,
            session: None,
            numeric: Default::default(),
            numeric_target: None,
            spin: None,
            detail_offset: 0,
            locked_details: Vec::new(),
            name_edit: Default::default(),
            rename_targets: Vec::new(),
            rename_row: None,
            component_tree_collapsed: false,
            details_config: Default::default(),
            detail_expansion: Default::default(),
            preserve_scale_ratio: false,
            transactions: Default::default(),
            error: None,
            world: UWorld::basic(),
            selected: Some(1),
            selection: ActorSelection {
                anchor: Some(1),
                ..Default::default()
            },
            wireframe_supported: false,
            camera: Camera::default(),
            panes: Default::default(),
            near_clip_plane: ue_engine::FSceneView::DEFAULT_NEAR_CLIP_PLANE,
            post_process: Default::default(),
            layout: Default::default(),
            layout_store: None,
            layout_dirty: false,
            menu: None,
            menu_origin: None,
            context_panel: None,
            submenu: None,
            show_tooltips: true,
            menu_focus: None,
            menu_search: Default::default(),
            menu_start: 0,
            material_target: None,
            favorite_levels: Default::default(),
            exit_requested: false,
            menu_hover: None,
            menu_opened: Vec::new(),
            menu_pending: None,
            actor_menu_start: 0,
            preview: false,
            play_state: Default::default(),
            simulating: false,
            simulate_last: false,
            camera_start: false,
            game_gets_mouse_control: false,
            saved_editor_camera: None,
            play_camera: None,
            project_file: None,
            scroll: Default::default(),
            backend,
            home: Default::default(),
            project: None,
            watermark: String::new(),
            settings: None,
            resolution: Default::default(),
            remote_realtime_override: false,
            grids: Default::default(),
            mounts: None,
            default_surface: None,
            registry: Default::default(),
            package_indices: Default::default(),
            asset: None,
            browser: FContentBrowserState {
                shapes: true,
                ..Default::default()
            },
            other_browser: None,
            detail_search: Default::default(),
            filtered_expansion: Default::default(),
            actor_search: Default::default(),
            collapsed: false,
            drawable_only: false,
            selected_only: false,
            stack_headers: true,
        }
    }

    /// Expose the last editor operation failure to interactive and headless clients.
    pub fn last_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Validate a project and index its local packages before changing the active browser.
    pub fn open_project(
        &mut self,
        path: &std::path::Path,
        map: Option<&str>,
    ) -> Result<(), String> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("uproject"))
        {
            return Err("Expected a .uproject descriptor".into());
        }
        let descriptor = ue_projects::FProjectDescriptor::read(path)
            .map_err(|e| format!("Project descriptor failed: {e}"))?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("Invalid project filename")?;
        let dir = path.parent().ok_or("Missing project folder")?;
        let ini = dir.join("Config/DefaultEngine.ini");
        let config = if ini
            .try_exists()
            .map_err(|e| format!("Failed to check project config: {e}"))?
        {
            Some(
                ue_core::config::FConfigFile::read(&ini)
                    .map_err(|e| format!("Project settings failed: {e}"))?,
            )
        } else {
            None
        };
        let near_clip_plane = ue_engine::FSceneView::configured_near_clip(config.as_ref())
            .map_err(|e| format!("Editor camera settings: {e}"))?;
        let post_process = config
            .as_ref()
            .map(ue_engine::FPostProcessSettings::from_config)
            .transpose()
            .map_err(|e| format!("Editor exposure failed: {e}"))?
            .unwrap_or_default();
        let content = dir.join("Content");
        let registry = if content
            .try_exists()
            .map_err(|e| format!("Failed to locate content: {e}"))?
        {
            asset_registry::FAssetRegistry::scan_game(&content)
                .map_err(|e| format!("Project asset scan failed: {e}"))?
        } else {
            Default::default()
        };
        if let Some(first) = registry.errors.first() {
            if registry.assets.is_empty() {
                return Err(format!("No readable packages: {first}"));
            }
            tracing::warn!(skipped=registry.errors.len(),%first,"Project contains unreadable packages");
        }
        if let Some(target) = map
            && !registry
                .assets
                .iter()
                .any(|a| a.class == "World" && a.package_name == target)
        {
            return Err(format!("Unknown map {target}"));
        }
        let default_surface = ue_engine::materials::FMaterialDefaultPaths::load(config.as_ref())
            .map_err(|e| format!("Project default material: {e}"))?;
        let mounts = game_project_generation::UTemplateProjectDefs::read(&content)
            .map_err(|e| format!("Project content mounts failed: {e}"))?;
        let settings = dir.join("Saved/Config/WindowsEditor/EditorPerProjectUserSettings.ini");
        let mut preserve = false;
        let mut layers = Vec::new();
        if let Some(root) = std::env::var_os("UE_ENGINE_DIR").filter(|s| !s.is_empty())
            && let Some(base) = ue_core::config::FConfigFile::optional(
                &std::path::PathBuf::from(root).join("Config/BaseEditorPerProjectUserSettings.ini"),
            )
            .map_err(|e| format!("Read viewport defaults: {e}"))?
        {
            layers.push(base);
        }
        for layer in [
            &dir.join("Config/DefaultEditorPerProjectUserSettings.ini"),
            &settings,
        ] {
            if let Some(file) = ue_core::config::FConfigFile::optional(layer)
                .map_err(|e| format!("Read editor preferences: {e}"))?
            {
                preserve = file
                    .get_bool("SelectionDetails", "PreserveScaleRatio")
                    .unwrap_or(preserve);
                layers.push(file);
            }
        }
        let grids = ULevelEditorViewportSettings::from_layers(&layers)
            .map_err(|e| format!("Load snap grids: {e}"))?;
        self.set_content(
            name.into(),
            registry,
            map.or_else(|| config.as_ref().and_then(|c| c.startup_map())),
        );
        self.movie_render_pipeline = descriptor.editor_plugin_enabled("MovieRenderPipeline", false);
        self.home.load(path, &layers);
        for file in &layers {
            self.sound
                .configure(file)
                .map_err(|e| format!("Editor sound settings: {e}"))?;
            if let Some(prefix) = file
                .values("LevelEditor", "ProjectNameWatermarkPrefix")
                .last()
            {
                self.watermark = prefix.trim_matches('"').to_owned();
            }
            if let Some(value) = file
                .repeated(Self::PLAY_SETTINGS, "LastExecutedPlayModeType")
                .last()
            {
                self.simulate_last = *value == "PlayMode_Simulate";
            }
            if let Some(value) = file
                .repeated(Self::PLAY_SETTINGS, "LastExecutedPlayModeLocation")
                .last()
            {
                self.camera_start = *value == "PlayLocation_CurrentCameraLocation";
            }
            if let Some(enabled) = file.get_bool(Self::PLAY_SETTINGS, "GameGetsMouseControl") {
                self.game_gets_mouse_control = enabled;
            }
        }
        self.project_file = Some(path.to_owned());
        self.settings = Some(settings);
        self.grids = grids;
        self.grids.apply(&mut self.camera.widget);
        self.preserve_scale_ratio = preserve;
        self.near_clip_plane = near_clip_plane;
        self.post_process = post_process;
        self.layout = layout::LevelLayout::project();
        self.panes = Default::default();
        self.mounts = Some(mounts);
        self.default_surface = default_surface;
        if let Some(i) = self.asset {
            self.show_map(i)
                .map_err(|e| format!("Startup map failed: {e}"))?;
            self.asset = None;
        }
        if let Some(target) = map
            && self.world.partition.is_none()
        {
            return Err(format!("No actors loaded for {target}"));
        }
        self.restore_panes(&layers);
        Ok(())
    }

    /// Sort the configured startup package first without loading actors into the transient level.
    pub fn set_content(
        &mut self,
        name: String,
        mut registry: asset_registry::FAssetRegistry,
        startup: Option<&str>,
    ) {
        self.restore();
        self.home = Default::default();
        self.favorite_levels.clear();
        self.settings = None;
        self.grids = Default::default();
        self.grids.apply(&mut self.camera.widget);
        self.layout_store = None;
        self.layout_dirty = false;
        self.preserve_scale_ratio = false;
        self.near_clip_plane = ue_engine::FSceneView::DEFAULT_NEAR_CLIP_PLANE;
        self.post_process = Default::default();
        let target = startup.map(|s| s.split_once('.').map_or(s, |(path, _)| path));
        registry.assets.sort_by_key(|a| {
            (
                Some(a.package_name.as_str()) != target,
                a.class != "World",
                a.thumbnail.is_none(),
            )
        });
        self.material = None;
        self.texture = None;
        self.skeleton = None;
        self.status_bar.live_link_hub = std::env::var_os("UE_ENGINE_DIR").is_some_and(|root| {
            std::path::Path::new(&root)
                .join("Plugins/Animation/LiveLinkHub/LiveLinkHub.uplugin")
                .is_file()
        });
        self.status_bar.compiler_available = std::env::var_os("PATH").is_some_and(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                dir.join(format!("rustc{}", std::env::consts::EXE_SUFFIX))
                    .is_file()
            })
        });
        self.locked_details.clear();
        self.movie_render_pipeline = false;
        self.project = Some(name);
        self.watermark.clear();
        self.project_file = None;
        self.simulate_last = false;
        self.camera_start = false;
        self.game_gets_mouse_control = false;
        self.layout.use_project_frame();
        if let Err(e) = self.sound.stop() {
            self.error = Some(format!("Close project audio: {e}"))
        }
        self.sound = Default::default();
        self.mounts = None;
        self.default_surface = None;
        self.status_bar.content_open = false;
        self.other_browser = None;
        self.browser = Default::default();
        self.browser.config.index(&registry.assets);
        self.browser.paths = content_browser::SPathView::new(&registry.assets);
        self.package_indices = registry
            .assets
            .iter()
            .enumerate()
            .map(|(index, asset)| (asset.package_name.to_ascii_lowercase(), index))
            .collect();
        self.registry = registry;
        self.browser.search = Default::default();
        self.refilter();
        self.browser.shapes = false;
        self.asset = self
            .registry
            .assets
            .first()
            .filter(|a| Some(a.package_name.as_str()) == target)
            .map(|_| 0);
        if self.asset.is_some() {
            self.selected = None;
            self.selection = Default::default();
        }
    }

    /// Drive Persona from a captured Slate pointer, including motion beyond the widget edges.
    pub fn drag_persona(
        &mut self,
        canvas: &Canvas,
        action: EPersonaAction,
        from: Point,
        to: Point,
    ) {
        let Some(editor) = &mut self.skeleton else {
            return;
        };
        let Some(rect) = canvas.anchor(Action::Persona(action)) else {
            return;
        };
        match action {
            EPersonaAction::Timeline => editor.scrub_track(rect, to.x),
            EPersonaAction::BlendInput => editor.set_blend_input(rect, to),
            EPersonaAction::Surface => {
                editor.execute(EPersonaAction::Orbit(to.x - from.x, from.y - to.y))
            }
            _ => {}
        }
    }

    /// Handle wheel gestures before the Details panel attempts to scroll the bone hierarchy.
    pub fn wheel_persona(&mut self, canvas: &Canvas, point: Point, delta: f32) -> bool {
        let Some(editor) = &mut self.skeleton else {
            return false;
        };
        let Some(Action::Persona(action)) = canvas.at(point) else {
            return false;
        };
        if delta == 0. {
            return false;
        }
        let steps = delta.signum() as i32;
        match action {
            EPersonaAction::Surface => editor.execute(EPersonaAction::Zoom(steps)),
            EPersonaAction::Timeline => editor.execute(EPersonaAction::Pose(steps)),
            _ => return false,
        }
        true
    }

    /// Update the active sequence without scheduling work for static asset previews.
    pub fn tick_animation(&mut self, now: Instant, focused: bool) -> Result<bool, String> {
        let Some(editor) = &mut self.skeleton else {
            return Ok(false);
        };
        editor
            .tick(now, focused)
            .map_err(|e| format!("Animation playback: {e}"))
    }

    /// Project the current mesh into the physical Slate rectangle captured during layout.
    pub fn mesh_preview(
        &mut self,
        canvas: &Canvas,
    ) -> Result<Option<rhi::FRHIMeshPreview>, String> {
        let Some(editor) = &mut self.skeleton else {
            return Ok(None);
        };
        let Some(rect) = canvas.anchor(Action::Persona(skeleton_editor::EPersonaAction::Surface))
        else {
            return Ok(None);
        };
        editor
            .mesh_preview(canvas.transform.rect(rect))
            .map_err(|e| format!("Level mesh viewport: {e}"))
    }

    /// Start the play session only after the world and player have finished initialization.
    pub fn begin_play_session(&mut self) {
        self.play_state = EPlaySessionState::Playing;
        self.play_notification(if self.simulating {
            "StartSimulate"
        } else {
            "StartPlayInEditor"
        });
    }

    /// Keep editor sound failures independent of the state transition being announced.
    fn play_notification(&mut self, event: &str) {
        let Some(mounts) = self.mounts.as_ref() else {
            return;
        };
        if let Err(error) = self.sound.notify(event, |package| mounts.resolve(package)) {
            tracing::warn!(%event,%error,"Editor notification unavailable");
        }
    }

    /// Poll preview completion without closing the editor on a missing audio endpoint.
    pub fn tick_audio(&mut self) -> bool {
        match self.sound.tick() {
            Ok(active) => active,
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    /// Access the active bone hierarchy for editor command routing and automation.
    pub fn skeleton_editor(&self) -> Option<&skeleton_editor::FSkeletonEditor> {
        self.skeleton.as_ref()
    }

    /// Resolve texture sources and material parents on asset activation outside the paint pass.
    pub fn activate(&mut self, index: usize) -> Result<(), String> {
        self.detail_offset = 0;
        let asset = self
            .assets()
            .get(index)
            .ok_or_else(|| format!("Unknown package index {index}"))?;
        let mut skeleton = if matches!(
            asset.class.as_str(),
            "Skeleton"
                | "SkeletalMesh"
                | "AnimSequence"
                | "AnimBlueprint"
                | "BlendSpace"
                | "BlendSpace1D"
                | "AimOffsetBlendSpace"
                | "AimOffsetBlendSpace1D"
        ) {
            Some(
                skeleton_editor::FSkeletonEditor::open(&asset.path, &asset.class, |package| {
                    let Some(mounts) = &self.mounts else {
                        return Ok(None);
                    };
                    mounts
                        .resolve(package)
                        .map_err(|e| format!("Skeleton path {package}: {e}"))
                })
                .map_err(|e| format!("Preview {}: {e}", asset.name))?,
            )
        } else {
            None
        };
        if !self.wireframe_supported
            && let Some(view) = &mut skeleton
        {
            view.use_bone_preview()
        }
        let texture = if asset.class == "Texture2D" {
            match texture_editor::STextureEditorViewport::open(&asset.path, &asset.name) {
                Ok(v) => Some(v),
                Err(e) => {
                    tracing::warn!(reason=%e,"Texture preview unavailable");
                    None
                }
            }
        } else {
            None
        };
        let mut preview = None;
        if matches!(
            asset.class.as_str(),
            "MaterialInstanceConstant" | "Material"
        ) {
            let graph = ue_engine::material_input::FMaterialGraph::load(&asset.path, |path| {
                let Some(mounts) = &self.mounts else {
                    return Ok(None);
                };
                mounts
                    .resolve(path)
                    .map_err(|e| format!("Material reference {path} failed: {e}"))
            })
            .map_err(|e| format!("Material {} failed: {e}", asset.name))?;
            preview = Some(material_editor::FMaterialInstanceEditor::new(graph));
        }
        self.show_map(index)
            .map_err(|e| format!("Package activation failed: {e}"))?;
        self.locked_details.clear();
        self.material = preview;
        self.texture = texture;
        self.skeleton = skeleton;
        self.asset = Some(index);
        self.selected = None;
        self.selection = Default::default();
        Ok(())
    }

    /// Open a separate read-only view of a native map and preserve the current editing session.
    pub fn show_map(&mut self, index: usize) -> Result<(), String> {
        let asset = self
            .assets()
            .get(index)
            .ok_or_else(|| format!("Invalid map index {index}"))?;
        if asset.class != "World" {
            return Ok(());
        }
        let Some(mut world) =
            UWorld::bounds(self.assets(), asset).map_err(|e| format!("Map bounds failed: {e}"))?
        else {
            self.restore();
            return Ok(());
        };
        if self.mounts.is_some() {
            let bytes = std::fs::read(&asset.path)
                .map_err(|e| format!("Failed to read {}: {e}", asset.path.display()))?;
            if let Err(e) = world.load_world_settings(&bytes, true) {
                tracing::warn!(reason=%e,"Cannot load map settings");
            }
            if let Some(views) = self.grids.editor_views(&asset.package_name, &asset.name) {
                world.editor_views = views.to_vec();
            } else {
                match ue_engine::FLevelViewportInfo::read(&bytes) {
                    Ok(views) => world.editor_views = views,
                    Err(e) => tracing::warn!(reason=%e,"Cannot load saved editor camera"),
                }
            }
        }
        if let (Some(mounts), Some(partition)) = (&self.mounts, &world.partition)
            && partition
                .persistent_level
                .as_ref()
                .is_some_and(|level| !level.meshes.is_empty() || !level.attached.is_empty())
        {
            let scene = ue_engine::mesh::FStaticMeshScene::load(
                EMeshView::Source,
                partition,
                self.assets(),
                self.default_surface.as_deref(),
                |name| mounts.resolve(name),
            )
            .map_err(|e| format!("Load {} geometry: {e}", asset.name))?;
            if scene.triangles() > 0 {
                world
                    .show_geometry(scene)
                    .map_err(|e| format!("Display {}: {e}", asset.name))?;
            } else {
                tracing::warn!(map=%asset.name,unresolved=?scene.unresolved,"No supported source geometry");
            }
        }
        if let (Some(mounts), Some(partition)) = (&self.mounts, &mut world.partition) {
            partition
                .resolve_local_lights(&|name| mounts.resolve(name))
                .map_err(|e| format!("Load {} lights: {e}", asset.name))?;
            partition
                .resolve_decals(&|name| mounts.resolve(name))
                .map_err(|e| format!("Load {} decals: {e}", asset.name))?;
            partition
                .resolve_post_process_volumes(&|name| mounts.resolve(name))
                .map_err(|e| format!("Load {} post process assets: {e}", asset.name))?;
            if let Err(e) = ue_engine::camera_component::UCameraProxyMeshComponent::register(
                partition,
                |name| mounts.resolve(name),
            ) {
                tracing::warn!(reason=%e,"Camera visualization unavailable");
            }
        }
        world.editor_sprites = self.load_sprites(&world);
        self.hierarchy = scene_outliner::FActorHierarchy::load(&world);
        self.collapsed = false;
        self.locked_details.clear();
        let old = std::mem::replace(&mut self.world, world);
        let transactions = std::mem::take(&mut self.transactions);
        if self.session.is_none() {
            self.session = Some(EditingSession {
                world: old,
                transactions,
                camera: std::mem::take(&mut self.camera),
                panes: std::mem::take(&mut self.panes),
                selected: self.selected,
                selection: std::mem::take(&mut self.selection),
                scroll: self.scroll,
            });
        }
        self.panes = Default::default();
        self.camera.projection = ELevelViewportType::Perspective;
        self.selected = None;
        self.selection = Default::default();
        self.material = None;
        self.texture = None;
        self.skeleton = None;
        self.asset = Some(index);
        self.scroll = Default::default();
        self.grids.apply(&mut self.camera.widget);
        self.reset_view();
        Ok(())
    }

    /// Load native source or collision geometry or return to the previous descriptor view.
    pub fn toggle_mesh(&mut self, mode: EMeshView) -> Result<(), String> {
        let partition = self.world.partition.as_ref().ok_or("Open a map first")?;
        if self.world.geometry.as_ref().is_some_and(|s| s.mode == mode) {
            self.world
                .set_runtime_bounds(partition.runtime_bounds)
                .map_err(|e| format!("Failed to restore bounds: {e}"))?;
        } else {
            let mounts = self.mounts.as_ref().ok_or("No project content mounts")?;
            let mut scene = ue_engine::mesh::FStaticMeshScene::load(
                mode,
                partition,
                self.assets(),
                self.default_surface.as_deref(),
                |name| mounts.resolve(name),
            )
            .map_err(|e| format!("Failed to resolve geometry: {e}"))?;
            self.transactions
                .restore_materials(&mut scene)
                .map_err(|e| format!("Reload component materials: {e}"))?;
            self.world
                .show_geometry(scene)
                .map_err(|e| format!("Geometry visualization failed: {e}"))?;
        }
        self.reset_view();
        Ok(())
    }

    /// Resume the original level and camera after inspecting partition bounds.
    fn restore(&mut self) {
        if let Some(state) = self.session.take() {
            self.browser.synced_asset = None;
            self.locked_details.clear();
            self.world = state.world;
            self.transactions = state.transactions;
            self.hierarchy = scene_outliner::FActorHierarchy::load(&self.world);
            self.camera = state.camera;
            self.panes = state.panes;
            self.grids.apply(&mut self.camera.widget);
            self.selected = state.selected;
            self.selection = state.selection;
            self.scroll = state.scroll;
            self.asset = None;
            self.material = None;
            self.texture = None;
            self.skeleton = None;
        }
    }

    /// Fit visible static mesh actor bounds when opening a map.
    fn reset_view(&mut self) {
        let projection = self.camera.projection;
        self.camera = Camera {
            projection,
            game_view: self.camera.game_view,
            realtime: self.camera.realtime,
            preview_resolution: self.camera.preview_resolution,
            screen_percentage: self.camera.screen_percentage,
            fov_angle: self.camera.fov_angle,
            flags: self.camera.flags,
            last_flags: self.camera.last_flags,
            sprite_visibility: self.camera.sprite_visibility,
            alignment: self.camera.alignment,
            mode: self.camera.mode,
            buffer: self.camera.buffer,
            speed: self.camera.speed,
            widget: self.camera.widget,
            fixed_exposure: self.camera.fixed_exposure,
            ev100: self.camera.ev100,
            ..Default::default()
        };
        if projection == ELevelViewportType::Perspective
            && let Some(pose) = self.world.perspective_view()
        {
            self.camera.pose = Some(pose);
        } else if self.world.partition.is_some() || projection != ELevelViewportType::Perspective {
            self.camera.tilt = 0.66;
            self.camera.frame = self.world.frame(None);
        }
    }

    /// Identify the editor preview independently of any browser thumbnail for the same asset.
    pub fn texture_preview(&self) -> Option<&std::sync::Arc<slate_core::FObjectThumbnail>> {
        self.texture
            .as_ref()
            .map(texture_editor::STextureEditorViewport::source)
    }

    /// Return the active project's ordered native package metadata.
    pub fn assets(&self) -> &[asset_registry::FAssetData] {
        &self.registry.assets
    }

    /// Report rejected packages without making unrelated content inaccessible.
    pub fn package_errors(&self) -> &[String] {
        &self.registry.errors
    }

    /// Keep the inspector bound to its own ordered set while viewport selection changes.
    fn detail_selection(&self) -> (Option<usize>, &[usize]) {
        if let Some((&active, others)) = self.locked_details.split_last() {
            (Some(active), others)
        } else {
            (self.selected, &self.selection.earlier)
        }
    }

    /// Capture the inspected actors so a later selection change cannot redirect the rename.
    fn start_rename(&mut self) {
        if self.world.partition.is_none() || self.world.geometry.is_none() {
            return;
        }
        let (Some(active), others) = self.detail_selection() else {
            return;
        };
        let label = &self.world.actors[active].label;
        let same = others.iter().all(|&i| self.world.actors[i].label == *label);
        self.rename_targets = others.iter().copied().chain([active]).collect();
        self.name_edit.enter(if same { label } else { "" });
    }

    /// Group the selection and reveal the new folder for inline editing.
    fn create_folder(&mut self) {
        if self.preview || self.world.partition.is_none() {
            return;
        }
        let actors: Vec<_> = self
            .selection
            .earlier
            .iter()
            .copied()
            .chain(self.selected)
            .collect();
        match self.transactions.create_folder(
            &mut self.world,
            &actors,
            self.selection.folder,
            &self.hierarchy,
        ) {
            Ok(id) => {
                self.hierarchy.rebuild(&self.world);
                self.select_actor(None);
                self.selection.folder = Some(id);
                self.actor_search.input.clear();
                self.drawable_only = false;
                self.selected_only = false;
                self.rename_outliner();
            }
            Err(e) => self.error = Some(format!("Group selection: {e}")),
        }
    }

    /// Route the level rename command to a visible folder or single actor.
    fn rename_outliner(&mut self) -> bool {
        if let Some(id) = self.selection.folder {
            let item = Item::Folder(id);
            if self.preview || !(0..3).any(|i| self.layout.tabs.active(i) == Some(Panel::Outliner))
            {
                return false;
            }
            self.hierarchy.reveal_item(item);
            if !self.outliner().rows().iter().any(|r| r.item == item) {
                return false;
            }
            let Some(folder) = self
                .world
                .partition
                .as_ref()
                .and_then(|p| p.folders.get(&id))
            else {
                return false;
            };
            self.collapsed = false;
            self.scroll.reveal = Some(item);
            self.rename_row = Some(item);
            self.name_edit.enter(&folder.label);
            return true;
        }
        let Some(index) = self.selected else {
            return false;
        };
        if self.preview
            || self.world.partition.is_none()
            || self.world.geometry.is_none()
            || !self.selection.earlier.is_empty()
            || !(0..3).any(|i| self.layout.tabs.active(i) == Some(Panel::Outliner))
        {
            return false;
        }
        self.hierarchy.reveal(index);
        if !self.visible_actors().contains(&index) {
            return false;
        }
        self.collapsed = false;
        self.scroll.reveal = Some(Item::Actor(index));
        self.rename_targets = vec![index];
        self.rename_row = Some(Item::Actor(index));
        self.name_edit.enter(&self.world.actors[index].label);
        true
    }

    /// Revalidate the current text after typing, pasting or restoring editor history.
    fn rename_error(&self) -> Option<String> {
        let Item::Folder(id) = self.rename_row? else {
            return None;
        };
        transaction::UTransBuffer::validate_folder(
            &self.world,
            id,
            self.name_edit.input.text().trim(),
        )
        .err()
    }

    /// Commit one label transaction and re-sort siblings without changing viewport selection.
    fn finish_rename(&mut self, commit: bool) {
        if !self.name_edit.input.focused {
            return;
        }
        let commit = commit && self.rename_error().is_none();
        self.name_edit.input.commit();
        let row = self.rename_row.take();
        let targets = std::mem::take(&mut self.rename_targets);
        let value = self.name_edit.input.text().trim();
        if !commit {
            return;
        }
        let result = match row {
            Some(Item::Folder(id)) => self.transactions.rename_folder(&mut self.world, id, value),
            _ if value.is_empty() => return,
            _ => self.transactions.rename(&mut self.world, &targets, value),
        };
        if let Err(e) = result {
            self.error = Some(format!("Rename selection: {e}"));
        } else {
            self.hierarchy.sort_children(&self.world);
            if row.is_some() {
                self.scroll.reveal = row;
            }
        }
    }

    /// Pin the displayed actors or reconnect Details to the current viewport selection.
    fn toggle_details_lock(&mut self) {
        if !self.locked_details.is_empty() {
            self.locked_details.clear();
            self.detail_offset = 0;
        } else if self.world.partition.is_some()
            && self.asset.is_none()
            && let Some(active) = self.selected
        {
            self.locked_details
                .extend_from_slice(&self.selection.earlier);
            self.locked_details.push(active);
        }
    }

    /// Build the current inspector from the selected object and per-view state.
    fn details(
        &self,
        transform: slate_core::FSlateLayoutTransform,
    ) -> property_editor::SDetailsView<'_, Action> {
        let (active, earlier) = self.detail_selection();
        property_editor::SDetailsView {
            config: &self.details_config,
            detail: Action::Detail,
            children: active
                .and_then(|i| self.world.instance_components.get(&i))
                .map_or(&[], Vec::as_slice),
            numeric: self
                .numeric_target
                .as_ref()
                .map(|(_, field, axis)| (*field, *axis, &self.numeric)),
            name_edit: (
                self.rename_row.is_none().then_some(&self.name_edit),
                Action::ActorName,
            ),
            lock: (Action::LockDetails, !self.locked_details.is_empty()),
            name_area_padding: slate_core::layout::FMargin {
                left: 10,
                top: 4,
                ..Default::default()
            },
            transform,
            search: &self.detail_search,
            search_actions: [Action::DetailSearch, Action::ClearDetailSearch],
            expansion: if self.filtering_details() {
                &self.filtered_expansion
            } else {
                &self.detail_expansion
            },
            toggle_category: Action::DetailCategory,
            assets: self.assets(),
            package_indices: &self.package_indices,
            property_asset: Action::PropertyAsset,
            pick_material: Action::PickMaterial,
            reset_material: Action::ResetMaterial,
            offset: self.detail_offset,
            scroll_action: Action::ScrollBar(Panel::Details),
            root: active
                .filter(|_| earlier.is_empty())
                .and_then(|i| self.world.roots.get(&i)),
            tree: (!self.component_tree_collapsed, Action::ToggleComponentTree),
            mobility: Action::Mobility,
            preserve_scale_ratio: self.preserve_scale_ratio,
            geometry: self.world.geometry.as_ref(),
            partition: self.world.partition.as_ref(),
            asset: self.asset.and_then(|i| self.assets().get(i)),
            earlier,
            actor: active.map(|i| (i, &self.world.actors[i])),
        }
    }

    /// Match the current panel contents to the track used in paint.
    fn scroll_track(&self, canvas: &Canvas, panel: Panel) -> Option<slate::SScrollBar> {
        let b = canvas.draw.bounds;
        if panel == Panel::Content && self.project.is_some() && !self.browser.shapes {
            let bounds = if self.status_bar.content_open {
                self.status_bar.overlay(b, self.layout.maximized)?.content
            } else {
                self.panel_content(b.width(), b.height(), panel)?
            };
            let browser = content_browser::SContentBrowser {
                bounds,
                view: self.browser.view,
            };
            return Some(browser.scrollbar(
                &self.browser.filtered,
                self.browser.synced_asset,
                self.browser.offset,
            ));
        }
        let r = self.panel_content(b.width(), b.height(), panel)?;
        match panel {
            Panel::Outliner => Some(self.outliner().scrollbar(r, canvas.transform)),
            Panel::Details if self.skeleton.is_some() => self
                .skeleton
                .as_ref()
                .map(|e| e.scrollbar(r, self.detail_offset)),
            Panel::Details if self.material.is_none() && self.texture.is_none() => {
                Some(self.details(canvas.transform).scrollbar(r))
            }
            _ => None,
        }
    }

    /// Cancel any pending reveal when the user explicitly scrolls a tree.
    fn set_panel_offset(&mut self, panel: Panel, offset: i32) {
        match panel {
            Panel::OutputLog => {}
            Panel::Details => {
                if let Some(editor) = &mut self.skeleton {
                    editor.manual_scroll()
                }
                self.detail_offset = offset
            }
            Panel::Outliner => {
                self.scroll = scene_outliner::FOutlinerScroll {
                    offset,
                    reveal: None,
                }
            }
            Panel::Content => {
                self.browser.synced_asset = None;
                self.browser.offset = offset;
            }
        }
    }

    /// Apply the Slate wheel step to the pane under the pointer.
    pub fn scroll_panel(&mut self, canvas: &Canvas, p: Point, delta: f32) -> bool {
        let b = canvas.draw.bounds;
        let Some(panel) = [Panel::Outliner, Panel::Details]
            .into_iter()
            .find(|&panel| {
                self.panel_content(b.width(), b.height(), panel)
                    .is_some_and(|r| r.contains(p))
            })
        else {
            return false;
        };
        let Some(bar) = self.scroll_track(canvas, panel) else {
            return false;
        };
        if p.y < bar.track.min.y || p.y >= bar.track.max.y {
            return false;
        }
        let next = bar
            .offset
            .saturating_sub((delta * slate::SScrollBar::WHEEL_STEP).round() as i32);
        self.set_panel_offset(panel, next.clamp(0, bar.range));
        true
    }

    /// Acquire a thumb relative to its original grab point.
    pub fn begin_panel_scroll(
        &mut self,
        canvas: &Canvas,
        panel: Panel,
        p: Point,
    ) -> Option<(Panel, i32)> {
        let bar = self.scroll_track(canvas, panel)?;
        if bar.range == 0 || !bar.track.contains(p) {
            return None;
        }
        let grab = bar.grab(p);
        if !bar.thumb.contains(p) {
            self.set_panel_offset(panel, bar.drag(p.y, grab));
        }
        Some((panel, grab))
    }

    /// Keep the original target captured until mouse release.
    pub fn drag_panel_scroll(&mut self, canvas: &Canvas, y: i32, (panel, grab): (Panel, i32)) {
        if let Some(bar) = self.scroll_track(canvas, panel) {
            self.set_panel_offset(panel, bar.drag(y, grab));
        }
    }

    /// Switch from package details to a live actor selection.
    pub fn select_actor(&mut self, actor: Option<usize>) {
        self.details_config.menu = None;
        self.name_edit.selected = false;
        self.finish_rename(true);
        self.commit_number(false);
        self.selection = ActorSelection {
            anchor: actor,
            ..Default::default()
        };
        if self.locked_details.is_empty() {
            self.detail_offset = 0;
        }
        self.asset = None;
        self.material = None;
        self.texture = None;
        self.skeleton = None;
        self.detail_search.focused = false;
        self.selected = actor.filter(|&i| i < self.world.actors.len());
        if let Some(i) = self.selected {
            self.collapsed = false;
            self.hierarchy.reveal(i);
            self.scroll.reveal = Some(Item::Actor(i));
        }
    }

    /// Collect selectable items in display order without changing world indices.
    fn visible_actors(&self) -> Vec<usize> {
        self.outliner()
            .rows()
            .iter()
            .filter_map(|r| match r.item {
                scene_outliner::Item::Actor(i) => Some(i),
                _ => None,
            })
            .collect()
    }

    /// Extend the current selection in the direction of the clicked tree row.
    pub fn click_row(&mut self, i: usize, control: bool, shift: bool) {
        self.execute(Action::Dismiss);
        if !shift {
            self.click_viewport(Some(i), control, false);
            return;
        }
        let rows = self.visible_actors();
        let Some(end) = rows.iter().position(|&item| item == i) else {
            return;
        };
        let anchor = self.selection.anchor;
        let start = rows
            .iter()
            .position(|&item| Some(item) == anchor)
            .unwrap_or_default();
        let mut order = std::mem::take(&mut self.selection.earlier);
        order.extend(self.selected);
        let mut seen: std::collections::HashSet<_> = order.iter().copied().collect();
        let mut range = rows[start.min(end)..=start.max(end)].to_vec();
        if start > end {
            range.reverse();
        }
        order.extend(range.into_iter().filter(|item| seen.insert(*item)));
        order.retain(|&item| item != i);
        self.select_actor(Some(i));
        self.selection = ActorSelection {
            folder: None,
            earlier: order,
            anchor,
        };
    }

    /// Apply a visible frustum selection once so the Outliner and Details share the active actor.
    pub fn select_frustum(&mut self, hits: &[usize], append: bool) {
        let mut order = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        if append {
            order.extend(self.selection.earlier.iter().copied().chain(self.selected));
            seen.extend(order.iter().copied());
        }
        for &i in hits {
            if i < self.world.actors.len() && seen.insert(i) {
                order.push(i)
            }
        }
        if append
            && order.len() == self.selection.earlier.len() + usize::from(self.selected.is_some())
        {
            return;
        }
        self.select_actor(order.pop());
        self.selection.earlier = order;
    }

    /// Toggle actors with Control and append new hits with Shift.
    pub fn click_viewport(&mut self, hit: Option<usize>, control: bool, shift: bool) {
        if self.camera.alignment.pick(&self.world, hit) {
            return;
        }
        let Some(i) = hit else {
            if !control {
                self.select_actor(None);
            }
            return;
        };
        if i >= self.world.actors.len() {
            return;
        }
        if !control && !shift {
            self.select_actor(hit);
            return;
        }
        let mut order = std::mem::take(&mut self.selection.earlier);
        order.extend(self.selected);
        if let Some(index) = order.iter().position(|&item| item == i) {
            if control {
                order.remove(index);
            }
        } else {
            order.push(i);
        }
        self.select_actor(order.pop());
        self.selection = ActorSelection {
            folder: None,
            earlier: order,
            anchor: hit,
        };
    }

    /// Share the same filtered order between selection, scrolling and paint.
    fn outliner(&self) -> scene_outliner::SSceneOutliner<'_> {
        scene_outliner::SSceneOutliner {
            height_remainder: 0.,
            width_remainder: 0.,
            label_share: self.label_share,
            hierarchy: &self.hierarchy,
            world: &self.world,
            selected: self.selected,
            earlier: &self.selection.earlier,
            folder: self.selection.folder,
            dirty_folders: &self.transactions.dirty_folders,
            dirty_actors: &self.transactions.dirty_actors,
            scroll: self.scroll,
            search: &self.actor_search.input,
            collapsed: self.collapsed,
            drawable_only: self.drawable_only,
            selected_only: self.selected_only,
            stack_headers: self.stack_headers,
        }
    }

    /// Route folder activation through the same history and scope as the source tree.
    pub fn open_browser_folder(&mut self, index: usize) {
        self.execute(Action::Path(content_browser::PathAction::Visit(index)));
    }

    /// Rebuild the result list only when the registry or query changes.
    fn refilter(&mut self) {
        self.browser.refresh(&self.registry.assets);
    }

    /// Select the current level package without activating it or changing the editing session.
    fn browse_level(&mut self) -> Result<(), String> {
        if self.browser.config.locked {
            return Ok(());
        }
        self.browser.config.class_filter = None;
        let package = self
            .world
            .map_package
            .as_deref()
            .ok_or("The active world has no package")?;
        let i = self
            .registry
            .assets
            .iter()
            .position(|a| a.package_name == package && a.class == "World")
            .ok_or_else(|| format!("Level {package} is missing from the asset registry"))?;
        self.browser
            .paths
            .sync_to_package(package)
            .map_err(|e| format!("Sync level folder: {e}"))?;
        self.browser.search.clear();
        self.browser.shapes = false;
        self.refilter();
        self.browser.synced_asset = Some(i);
        self.layout.tabs.show(Panel::Content, true);
        self.layout_dirty = true;
        Ok(())
    }

    /// Exchange the active browser without modifying the stored docking layout.
    fn set_content_drawer(&mut self, open: bool) {
        if open == self.status_bar.content_open {
            return;
        }
        self.browser.search.commit();
        self.browser.paths.search.commit();
        let other = self
            .other_browser
            .get_or_insert_with(|| self.browser.clone());
        std::mem::swap(&mut self.browser, other);
        self.status_bar.content_open = open;
        if open {
            self.status_bar.log.open = false;
            self.status_bar.content_drawer.summon(Instant::now());
            self.browser.search.focused = !self.browser.shapes;
            if self.browser.search.focused {
                self.browser.search.select_all();
            }
        } else {
            self.status_bar.content_drawer.end_resize(false);
        }
    }

    /// Keep clicks inside the overlay out of the viewport and dismiss it on outside focus.
    pub fn drawer_pointer(&mut self, window: Rect, point: Point, action: Option<Action>) -> bool {
        if self.menu.is_some() {
            return false;
        }
        let Some(overlay) = self.status_bar.overlay(window, self.layout.maximized) else {
            return false;
        };
        if (overlay.content.contains(point) || overlay.handle.contains(point))
            && point.y
                < status_bar::SStatusBar::content_area(window, self.layout.maximized)
                    .max
                    .y
        {
            return true;
        }
        if !matches!(
            action,
            Some(
                Action::ContentDrawer
                    | Action::OutputLog
                    | Action::Console
                    | Action::ClearCommand
                    | Action::CompleteCommand(_)
            )
        ) {
            self.dismiss_drawers();
        }
        false
    }

    /// Restore the docked browser after the overlay loses focus.
    pub fn dismiss_drawers(&mut self) {
        self.set_content_drawer(false);
        if self.status_bar.log.open {
            self.status_bar.log.open = false;
            self.status_bar.log.search.commit();
            self.status_bar.log.menu = None;
            self.status_bar.log.input.commit();
            self.status_bar.log.dismiss();
            self.status_bar.log_drawer.end_resize(false);
        }
    }

    /// Keep painting while a drawer is sliding into place.
    pub fn tick_drawer(&mut self, now: Instant) -> bool {
        self.status_bar
            .active_drawer()
            .is_some_and(|drawer| drawer.tick(now))
    }

    /// Zoom the active asset grid without sending the wheel event to the underlying camera.
    pub fn zoom_content(&mut self, window: Rect, p: Point, steps: f32, shift: bool) -> bool {
        if self.project.is_none()
            || self.browser.shapes
            || self.preview
            || self.menu.is_some()
            || self.home.active
        {
            return false;
        }
        let bounds = if let Some(drawer) = self.status_bar.overlay(window, self.layout.maximized) {
            if !self.status_bar.content_open {
                return false;
            }
            let mut bounds = drawer.content;
            bounds.clip(status_bar::SStatusBar::content_area(
                window,
                self.layout.maximized,
            ));
            bounds
        } else if let Some(panel) =
            self.panel_content(window.width(), window.height(), Panel::Content)
        {
            panel
        } else {
            return false;
        };
        let mut browser = content_browser::SContentBrowser {
            bounds,
            view: self.browser.view,
        };
        if !browser.asset_area().contains(p) {
            return false;
        }
        let bar = browser.scrollbar(
            &self.browser.filtered,
            self.browser.synced_asset,
            self.browser.offset,
        );
        let height = browser.view.stride().1;
        let first = (bar.offset / height) as usize * browser.columns();
        browser.view.zoom(steps, shift);
        self.browser.view = browser.view;
        let new_height = browser.view.stride().1;
        let offset = (first / browser.columns()) as i32 * new_height
            + bar.offset % height * new_height / height;
        self.browser.offset = browser
            .scrollbar(&self.browser.filtered, self.browser.synced_asset, offset)
            .offset;
        true
    }

    /// Route Content Browser wheel events through the active dock geometry.
    pub fn scroll_content(&mut self, bounds: Rect, p: Point, delta: i32) {
        use content_browser::BrowserWheel;
        if let Some(menu) = self.browser.config.popup {
            let config = &mut self.browser.config;
            let count = match menu {
                BrowserMenu::Filter => config.classes.len() + 1,
                BrowserMenu::History => config.history.len(),
                BrowserMenu::Paths(i) => self.browser.paths.subfolders(i).count(),
                _ => 0,
            };
            let visible = ((bounds.height() - 8) / 24).max(1) as usize;
            config.menu_scroll = config
                .menu_scroll
                .saturating_add_signed(delta as isize)
                .min(count.saturating_sub(visible));
            return;
        }
        let browser = content_browser::SContentBrowser {
            bounds,
            view: self.browser.view,
        };
        if self.project.is_none() {
            return;
        }
        let bar = browser.scrollbar(
            &self.browser.filtered,
            self.browser.synced_asset,
            self.browser.offset,
        );
        match browser.wheel(p, bar, delta) {
            BrowserWheel::Tree(action) => self.execute(Action::Path(action)),
            BrowserWheel::Scroll(offset)
                if !self.browser.shapes && browser.asset_area().contains(p) =>
            {
                self.set_panel_offset(Panel::Content, offset)
            }
            BrowserWheel::Scroll(_) => {}
        }
    }

    /// Keep transient folds separate from the unfiltered property tree.
    fn filtering_details(&self) -> bool {
        self.world.partition.is_some()
            && self.asset.is_none()
            && self.detail_selection().0.is_some()
            && !self.detail_search.text().trim().is_empty()
    }

    /// Expand matching categories and return to the first result.
    fn details_changed(&mut self) {
        self.detail_offset = 0;
        self.filtered_expansion = Default::default();
    }

    const BUFFERS: [(&str, ue_engine::ESceneTextureId); 6] = [
        (
            "r.BufferVisualizationTarget BaseColor",
            ue_engine::ESceneTextureId::BaseColor,
        ),
        (
            "r.BufferVisualizationTarget Metallic",
            ue_engine::ESceneTextureId::Metallic,
        ),
        (
            "r.BufferVisualizationTarget Specular",
            ue_engine::ESceneTextureId::Specular,
        ),
        (
            "r.BufferVisualizationTarget Roughness",
            ue_engine::ESceneTextureId::Roughness,
        ),
        (
            "r.BufferVisualizationTarget WorldNormal",
            ue_engine::ESceneTextureId::WorldNormal,
        ),
        (
            "r.BufferVisualizationTarget MaterialAO",
            ue_engine::ESceneTextureId::MaterialAO,
        ),
    ];

    /// Enumerate executable commands for both dispatch and completion.
    fn commands(selected: bool) -> impl Iterator<Item = (&'static str, Action)> {
        use ue_engine::EViewModeIndex;
        [
            (
                "viewmode visualizebuffer",
                Action::ViewMode(EViewModeIndex::VisualizeBuffer),
            ),
            (
                "viewmode wireframe",
                Action::ViewMode(EViewModeIndex::BrushWireframe),
            ),
            ("viewmode lit", Action::ViewMode(EViewModeIndex::Lit)),
            ("viewmode unlit", Action::ViewMode(EViewModeIndex::Unlit)),
            (
                "viewmode lightingonly",
                Action::ViewMode(EViewModeIndex::LightingOnly),
            ),
            ("show vignette", Action::Vignette),
            ("show fog", Action::Fog),
            ("show cameras", Action::Cameras),
            ("show billboardsprites", Action::BillboardSprites),
            ("show grid", Action::Grid),
            ("show meshedges", Action::MeshEdges),
            ("select none", Action::SelectNone),
            ("help", Action::Shortcuts),
            ("stat unit", Action::StatUnit),
            ("stat platform", Action::PlatformInfo),
        ]
        .into_iter()
        .chain(selected.then_some(("camera align", Action::FrameSelection)))
    }

    /// Refresh suggestions only when the user edits the expression.
    fn suggest_commands(&mut self) {
        self.status_bar.log.suggest(
            Self::commands(self.selected.is_some())
                .map(|(name, _)| name)
                .chain(Self::BUFFERS.map(|(name, _)| name)),
        );
    }

    /// Send text input to the focused field.
    pub fn character(&mut self, ch: char) {
        if self.home.active && self.menu.is_none() {
            if !self.home.name.insert(ch) {
                self.home.path.insert(ch);
            }
            return;
        }
        if self.searchable_menu() && !ch.is_control() {
            self.menu_search.focused = true;
            if self.menu_search.insert(ch) {
                self.menu_query_changed();
            }
            return;
        }
        if self.browser.config.input.insert(ch) {
            return;
        }
        if self.name_edit.input.insert(ch) {
            return;
        }
        if self.numeric.input.insert(ch) {
            return;
        }
        if self.status_bar.log.search.insert(ch) {
            self.status_bar.log.filter_changed();
            return;
        }
        if self.status_bar.log.input.insert(ch) {
            self.suggest_commands();
            return;
        }
        if self.detail_search.insert(ch) {
            self.details_changed();
            return;
        }
        if self.browser.paths.search.insert(ch) {
            self.browser.paths.filter_updated();
            return;
        }
        if self.browser.search.insert(ch) {
            self.refilter();
        }
        if self.actor_search.input.insert(ch) {
            self.scroll = Default::default();
            self.collapsed = false;
        }
    }

    /// Route selection shortcuts exclusively to the active editable field.
    pub fn select_text(&mut self, key: usize) {
        let fields = [
            &mut self.menu_search,
            &mut self.home.name,
            &mut self.home.path,
            &mut self.name_edit.input,
            &mut self.numeric.input,
            &mut self.status_bar.log.input,
            &mut self.status_bar.log.search,
            &mut self.actor_search.input,
            &mut self.detail_search,
            &mut self.browser.config.input,
            &mut self.browser.paths.search,
            &mut self.browser.search,
        ];
        if let Some(field) = fields.into_iter().find(|field| field.focused) {
            if key == 65 {
                field.select_all();
            } else {
                field.edit_key(key, true);
            }
        }
    }

    /// Consume undo and redo in focused fields even when their history is empty.
    pub fn restore_text(&mut self, redo: bool) -> bool {
        self.edit_text(|field| field.restore_edit(redo))
    }

    /// Copy a selected range and remove it only after the platform accepts the text.
    pub fn copy_text(
        &mut self,
        cut: bool,
        publish: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut result = Ok(());
        self.edit_text(|field| {
            let Some(text) = field.selected_text() else {
                return false;
            };
            result = publish(text).map_err(|e| format!("Copy selected text: {e}"));
            cut && result.is_ok() && field.key(46)
        });
        result
    }

    /// Request clipboard data only when an editable widget has focus.
    pub fn paste_text(
        &mut self,
        read: impl FnOnce() -> Result<Option<String>, String>,
    ) -> Result<(), String> {
        let mut result = Ok(());
        self.edit_text(|field| match read() {
            Ok(Some(text)) => field.paste(&text),
            Ok(None) => false,
            Err(e) => {
                result = Err(format!("Paste selected text: {e}"));
                false
            }
        });
        result
    }

    /// Rebuild the matching field's results after a local edit.
    fn edit_text(&mut self, edit: impl FnOnce(&mut slate::SSearchBox) -> bool) -> bool {
        if self.home.name.focused {
            edit(&mut self.home.name);
        } else if self.home.path.focused {
            edit(&mut self.home.path);
        } else if self.menu_search.focused && self.searchable_menu() {
            if edit(&mut self.menu_search) {
                self.menu_query_changed();
            }
        } else if self.status_bar.log.search.focused {
            if edit(&mut self.status_bar.log.search) {
                self.status_bar.log.filter_changed();
            }
        } else if self.status_bar.log.input.focused {
            if edit(&mut self.status_bar.log.input) {
                self.suggest_commands();
            }
        } else if self.actor_search.input.focused {
            if edit(&mut self.actor_search.input) {
                self.scroll = Default::default();
                self.collapsed = false;
            }
        } else if self.name_edit.input.focused {
            edit(&mut self.name_edit.input);
        } else if self.numeric.input.focused {
            edit(&mut self.numeric.input);
        } else if self.detail_search.focused {
            if edit(&mut self.detail_search) {
                self.details_changed();
            }
        } else if self.browser.config.input.focused {
            edit(&mut self.browser.config.input);
        } else if self.browser.paths.search.focused {
            if edit(&mut self.browser.paths.search) {
                self.browser.paths.filter_updated();
            }
        } else if self.browser.search.focused {
            if edit(&mut self.browser.search) {
                self.refilter();
            }
        } else {
            return false;
        }
        true
    }

    /// Cycle between the command field, its log drawer and the viewport.
    pub fn cycle_console(&mut self) -> bool {
        if self.menu.is_some()
            || self.name_edit.input.focused
            || self.numeric.input.focused
            || self.actor_search.input.focused
            || self.detail_search.focused
            || self.status_bar.log.search.focused
            || self.browser.config.input.focused
            || self.browser.paths.search.focused
            || self.browser.search.focused
        {
            return false;
        }
        let toggle = self.status_bar.log.input.focused || self.status_bar.log.open;
        self.execute(if toggle {
            Action::OutputLog
        } else {
            Action::Console
        });
        true
    }

    /// Consume editing keys before considering viewport shortcuts.
    pub fn search_key(&mut self, key: usize) -> bool {
        if key == 27 && self.status_bar.log.menu.take().is_some() {
            return true;
        }
        if self.status_bar.log.search.focused {
            if self.status_bar.log.search.key(key) {
                self.status_bar.log.filter_changed();
            }
            if key == 13 || key == 27 {
                self.status_bar.log.search.commit();
            }
            return true;
        }
        if key == 27 && self.details_config.menu.take().is_some() {
            return true;
        }
        if key == 27 && self.browser.config.popup.is_some() {
            self.execute(Action::Browser(BrowserAction::Dismiss));
            return true;
        }
        if self.browser.config.input.focused {
            if key == 13 {
                self.execute(Action::Browser(BrowserAction::Accept));
            } else {
                self.browser.config.input.key(key);
            }
            return true;
        }
        if key == 27 && self.status_bar.content_open {
            self.set_content_drawer(false);
            return true;
        }
        if self.name_edit.input.focused {
            match key {
                13 if self.rename_error().is_some() => {}
                13 => self.finish_rename(true),
                27 => self.finish_rename(false),
                _ => {
                    self.name_edit.input.key(key);
                }
            }
            return true;
        }
        if self.name_edit.selected && key == 113 {
            self.start_rename();
            return true;
        }
        if self.numeric.input.focused {
            match key {
                13 => self.commit_number(true),
                27 => {
                    self.numeric_target = None;
                    self.numeric.input.commit();
                }
                _ => {
                    self.numeric.input.key(key);
                }
            }
            return true;
        }
        if self.status_bar.log.input.focused {
            if let Some(command) = self.status_bar.log.key(key) {
                self.command(&command);
                self.status_bar.log.input.focused = true;
            } else if matches!(key, 8 | 46) {
                self.suggest_commands();
            }
            return true;
        }
        if self.actor_search.input.focused {
            if self.actor_search.input.key(key) {
                self.scroll = Default::default();
            }
            if key == 13 && !self.actor_search.input.text().is_empty() {
                self.actor_search.commit();
                let mut matches = self.outliner().matching_actors();
                self.select_actor(matches.pop());
                self.selection.earlier = matches;
            }
            return true;
        }
        if self.detail_search.focused {
            if self.detail_search.key(key) {
                self.details_changed();
            }
            if key == 27 {
                self.detail_search.focused = false;
            }
            return true;
        }
        if self.browser.paths.search.focused {
            if self.browser.paths.search.key(key) {
                self.browser.paths.filter_updated();
            }
            return true;
        }
        if !self.browser.search.focused {
            return key == 113 && self.rename_outliner();
        }
        if key == 13 {
            self.browser.config.remember(self.browser.search.text());
        }
        if self.browser.search.key(key) {
            self.refilter();
        }
        true
    }

    /// Release keyboard focus while preserving the current query.
    pub fn blur(&mut self) {
        self.home.path.commit();
        self.home.name.commit();
        self.menu_search.commit();
        self.browser.config.input.commit();
        self.name_edit.selected = false;
        self.finish_rename(true);
        self.commit_number(false);
        self.browser.search.commit();
        self.browser.paths.search.commit();
        self.detail_search.commit();
        if self.actor_search.input.focused {
            self.actor_search.commit();
        }
        self.actor_search.input.commit();
        self.status_bar.log.search.commit();
        self.status_bar.log.input.commit();
        self.status_bar.log.dismiss();
    }

    /// Apply a grid change and merge it with the latest saved editor settings.
    fn update_grid(&mut self, axis: usize) -> Result<(), String> {
        self.grids.apply(&mut self.camera.widget);
        let Some(path) = &self.settings else {
            return Ok(());
        };
        let mut file = ue_core::config::FConfigFile::optional(path)
            .map_err(|e| format!("Read snap preferences: {e}"))?
            .unwrap_or_default();
        self.grids
            .write_grid(axis, &mut file)
            .map_err(|e| format!("Update grid: {e}"))?;
        file.save_settings(path)
            .map_err(|e| format!("Save snap preferences: {e}"))
    }

    /// Include edits to the level that remains open behind an asset inspector.
    pub fn unsaved_packages(&self) -> usize {
        self.transactions.unsaved_packages()
            + self
                .session
                .as_ref()
                .map_or(0, |s| s.transactions.unsaved_packages())
    }

    const PLAY_SETTINGS: &'static str = "/Script/UnrealEd.LevelEditorPlaySettings";

    /// Persist only the selected play preference without overwriting other editor settings.
    fn save_play_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let Some(path) = &self.settings else {
            return Ok(());
        };
        let mut file = ue_core::config::FConfigFile::optional(path)
            .map_err(|e| format!("Read play preferences: {e}"))?
            .unwrap_or_default();
        file.set_string(Self::PLAY_SETTINGS, key, value)
            .map_err(|e| format!("Set {key}: {e}"))?;
        file.save_settings(path)
            .map_err(|e| format!("Save {key}: {e}"))
    }

    /// Repeat the last selected in-editor play mode.
    pub fn repeat_play(&self) -> Action {
        if self.simulate_last {
            Action::Simulate
        } else {
            Action::PlayInViewport
        }
    }

    /// Use the active viewport when no map start is available.
    fn has_player_start(&self) -> bool {
        self.world
            .partition
            .as_ref()
            .is_some_and(|p| !p.capsules.is_empty())
    }

    /// Resolve the current editor camera including orbit, focus and panning.
    pub fn play_start(&self, width: i32, height: i32) -> Option<ue_engine::FLevelViewportInfo> {
        if !self.camera_start && self.has_player_start() {
            return None;
        }
        let view = self.view(width, height);
        let [x, y, z] = view.forward;
        Some(ue_engine::FLevelViewportInfo {
            cam_position: view.origin,
            cam_rotation: self.camera.pose.filter(|_| !view.parallel).map_or_else(
                || {
                    [
                        z.clamp(-1., 1.).asin().to_degrees(),
                        y.atan2(x).to_degrees(),
                        0.,
                    ]
                },
                |p| p.cam_rotation,
            ),
        })
    }

    /// Merge the current scale lock into the latest per-project editor settings.
    fn save_scale_lock(&self) -> Result<(), String> {
        use ue_core::config::FConfigFile;
        let Some(path) = &self.settings else {
            return Ok(());
        };
        let mut config = FConfigFile::optional(path)
            .map_err(|e| format!("Reload editor preferences: {e}"))?
            .unwrap_or_default();
        config
            .set_bool(
                "SelectionDetails",
                "PreserveScaleRatio",
                self.preserve_scale_ratio,
            )
            .map_err(|e| format!("Set scale lock: {e}"))?;
        config
            .save_settings(path)
            .map_err(|e| format!("Save scale lock: {e}"))
    }

    /// Resolve both the header and its close control to the same captured tab.
    pub fn tab_close_target(&self, hit: Option<Action>) -> Option<Action> {
        if self.menu.is_some() {
            return None;
        }
        match hit {
            Some(Action::Tab(panel) | Action::Close(panel)) => Some(Action::Close(panel)),
            Some(Action::ViewportTab(_)) => Some(Action::ViewportTab(false)),
            _ => None,
        }
    }

    /// Summon a tab menu at the pointer without activating a background sibling.
    pub fn tab_context(&mut self, close: Action, point: Point) {
        self.context_panel = match close {
            Action::Close(panel) => Some(panel),
            Action::ViewportTab(false) => None,
            _ => return,
        };
        self.menu = None;
        self.open_menu(30, Some(Rect::new(point.x, point.y, point.x, point.y)));
    }

    /// Return the project identifier without its display watermark.
    pub fn project_name(&self) -> Option<&str> {
        self.project.as_deref()
    }

    /// Anchor project badge commands at the context click.
    pub fn project_badge_menu(&mut self, point: Point) {
        self.open_menu(
            Self::BADGE_MENU,
            Some(Rect::new(point.x, point.y, point.x, point.y)),
        );
    }

    /// Retain the invoking widget while the pointer moves into the popup.
    pub fn open_menu(&mut self, n: usize, origin: Option<Rect>) {
        self.execute(Action::Menu(n));
        self.menu_origin = origin;
    }

    /// Identify the immediate child on the active menu path.
    fn menu_child(&self, parent: Option<usize>) -> Option<usize> {
        std::iter::successors(self.submenu, |&n| Self::menu_parent(n))
            .find(|&n| Self::menu_parent(n) == parent)
    }

    /// Retain the original summon time for each surviving ancestor.
    fn summon(&mut self, target: Option<usize>, now: Instant) {
        self.submenu = target;
        self.menu_opened.retain(|&(id, _)| {
            std::iter::successors(target, |&n| Self::menu_parent(n)).any(|n| id == n)
        });
        if let Some(id) = target
            && !self.menu_opened.iter().any(|&(n, _)| n == id)
        {
            self.menu_opened.push((id, now));
        }
    }

    /// Cancel pointer-driven transitions without dismissing menus or keyboard focus.
    pub fn leave_pointer(&mut self) {
        self.show_tooltips = false;
        self.menu_hover = None;
        self.menu_pending = None;
    }

    /// Defer sibling changes while crossing an established submenu's approach path.
    pub fn hover_menu(&mut self, ui: &Canvas, point: Point, dx: i32, now: Instant) {
        const MIN_LIFETIME: Duration = Duration::from_millis(500);
        const CLOBBER_TIME: Duration = Duration::from_millis(500);
        self.show_tooltips = true;
        let row = self.menu.and_then(|_| ui.menu_entry(point));
        let key = row.map(|(owner, command, _)| (owner, command));
        if key == self.menu_hover {
            return;
        }
        self.menu_focus = None;
        self.menu_hover = key;
        self.menu_pending = None;
        let Some((owner, _, child)) = row else { return };
        let id = |action| match action {
            Action::SubMenu(n) => Some(n),
            _ => None,
        };
        let parent = owner.and_then(id);
        let requested = child.and_then(id);
        let open = self.menu_child(parent);
        if open == requested {
            return;
        }
        let target = requested.or(parent);
        if let Some(n) = open
            && self
                .menu_opened
                .iter()
                .any(|&(menu, start)| menu == n && now.duration_since(start) > MIN_LIFETIME)
            && let Some(left) = ui.menu_left(Action::SubMenu(n))
            && (point.x < left) == (dx >= 0)
        {
            self.menu_pending = Some((now + CLOBBER_TIME, target));
        } else {
            self.summon(target, now);
        }
    }

    /// Route popup navigation before viewport shortcuts and immersive mode.
    pub fn menu_key(&mut self, ui: &Canvas, key: usize) -> bool {
        if self.menu.is_none() {
            return false;
        }
        match key {
            27 if self.searchable_menu() && self.submenu.is_some() => {
                self.summon(None, Instant::now());
                self.menu_focus = None;
            }
            27 if self.searchable_menu() && !self.menu_search.text().is_empty() => {
                self.menu_search.clear();
                self.menu_query_changed();
            }
            27 => self.execute(Action::Dismiss),
            8 | 46 | 35 | 36 | 37 | 39 if self.searchable_menu() => {
                self.menu_search.focused = true;
                if self.menu_search.key(key) {
                    self.menu_query_changed();
                }
            }
            32 if self.searchable_menu() && self.menu_focus.is_none() => {}
            38 | 40 => {
                self.menu_pending = None;
                self.menu_hover = None;
                let owner = self.submenu.map(Action::SubMenu);
                if let Some(command) = ui.next_menu_command(owner, self.menu_focus, key == 38) {
                    self.menu_focus = Some(command);
                }
            }
            13 | 32 => {
                let selected = self.menu_focus.or_else(|| {
                    if self.searchable_menu() && !self.menu_search.text().is_empty() {
                        ui.next_menu_command(self.submenu.map(Action::SubMenu), None, false)
                    } else {
                        None
                    }
                });
                if let Some(command) = selected {
                    if command == Action::Exit {
                        self.exit_requested = true;
                    }
                    self.execute(command);
                }
            }
            48..=90 | 186..=222 if self.searchable_menu() => {}
            _ => return false,
        }
        true
    }

    /// Apply a pending menu change during normal window repaint.
    pub fn tick_menu(&mut self, now: Instant) -> bool {
        let Some((deadline, target)) = self.menu_pending else {
            return false;
        };
        if now < deadline {
            return true;
        }
        self.menu_pending = None;
        self.summon(target, now);
        false
    }

    /// Keep an edit transaction alive when clicking the same field again.
    pub fn editing(&self, action: Action) -> bool {
        match action {
            Action::Home(EHomeAction::Name) => self.home.name.focused,
            Action::Home(EHomeAction::Path) => self.home.path.focused,
            Action::MenuSearch => self.menu_search.focused,
            Action::Log(ELogAction::Search) => self.status_bar.log.search.focused,
            Action::LogConsole | Action::Console => self.status_bar.log.input.focused,
            Action::Browser(BrowserAction::Edit) => self.browser.config.input.focused,
            Action::Search => self.browser.search.focused,
            Action::Path(content_browser::PathAction::Search) => self.browser.paths.search.focused,
            Action::OutlinerSearch => self.actor_search.input.focused,
            Action::EditNumber(f, a) | Action::Scrub(f, a) => self
                .numeric_target
                .as_ref()
                .is_some_and(|(_, field, axis)| (f, a) == (*field, *axis)),
            Action::ActorName => self.rename_row.is_none() && self.name_edit.input.focused,
            Action::OutlinerName => self.rename_row.is_some() && self.name_edit.input.focused,
            Action::DetailSearch => self.detail_search.focused,
            _ => false,
        }
    }

    /// Move the insertion point before focus changes invalidate the current text layout.
    pub fn place_cursor(&mut self, canvas: &Canvas, action: Action, x: i32, extend: bool) -> bool {
        if action == Action::ActorName && self.name_edit.selected {
            self.start_rename();
            return self.name_edit.input.focused;
        }
        let field = match action {
            Action::ActorName | Action::OutlinerName if self.editing(action) => {
                &mut self.name_edit.input
            }
            Action::Home(EHomeAction::Name) => &mut self.home.name,
            Action::Home(EHomeAction::Path) => &mut self.home.path,
            Action::MenuSearch => &mut self.menu_search,
            Action::Log(ELogAction::Search) => &mut self.status_bar.log.search,
            Action::LogConsole | Action::Console => &mut self.status_bar.log.input,
            Action::Browser(BrowserAction::Edit) => &mut self.browser.config.input,
            Action::Search => &mut self.browser.search,
            Action::Path(content_browser::PathAction::Search) => &mut self.browser.paths.search,
            Action::OutlinerSearch => &mut self.actor_search.input,
            Action::EditNumber(..) | Action::Scrub(..) if self.editing(action) => {
                &mut self.numeric.input
            }
            Action::DetailSearch => &mut self.detail_search,
            _ => return false,
        };
        field.place_cursor(canvas, action, x, extend);
        true
    }

    /// Apply the clicked eye to selected peers and merge subsequent drag targets into the same undo.
    pub fn change_eye(&mut self, item: Item, drag: Option<bool>) -> Option<bool> {
        let mut members = match item {
            Item::Actor(i) => vec![i],
            _ => self.hierarchy.descendants(item),
        };
        let first = *members.first()?;
        let show = drag.unwrap_or_else(|| {
            !members
                .iter()
                .any(|&i| self.world.editor_visibility(i) == Some(true))
        });
        if drag.is_none()
            && matches!(item, Item::Actor(_))
            && (self.selected == Some(first) || self.selection.earlier.contains(&first))
        {
            members.clone_from(&self.selection.earlier);
            members.extend(self.selected);
        }
        self.transactions
            .set_editor_visibility(&mut self.world, members, show, drag.is_some());
        Some(show)
    }

    /// Resolve the hierarchy toggle from selected roots before expanding attached descendants.
    fn change_selection_visibility(&mut self, action: Action) {
        let roots = self.selection.earlier.iter().copied().chain(self.selected);
        let show = match action {
            Action::ToggleSelectedHierarchyVisibility => roots
                .clone()
                .all(|i| self.world.editor_visibility(i) == Some(false)),
            Action::HideSelected => false,
            _ => true,
        };
        let members = match action {
            Action::ShowAll => (0..self.world.actors.len()).collect(),
            Action::ToggleSelectedHierarchyVisibility | Action::ShowSelectedHierarchy => roots
                .flat_map(|i| self.hierarchy.descendants(Item::Actor(i)))
                .collect(),
            _ => roots.collect(),
        };
        self.transactions
            .set_editor_visibility(&mut self.world, members, show, false);
    }

    /// Resolve commands against the current selection and scene.
    pub fn execute(&mut self, action: Action) {
        self.end_axis();
        self.blur();
        if !matches!(
            action,
            Action::ContentDrawer
                | Action::DockInLayout
                | Action::DrawerSurface
                | Action::Search
                | Action::ClearSearch
                | Action::PreviewSound(_)
                | Action::FolderTile(_)
                | Action::Browser(_)
                | Action::Path(_)
                | Action::ScrollBar(Panel::Content)
                | Action::Shapes(_)
                | Action::Menu(6)
                | Action::ResizeDrawer
        ) {
            self.set_content_drawer(false);
        }
        if !matches!(action, Action::Log(_)) {
            self.status_bar.log.menu = None;
        }
        if !matches!(action, Action::Detail(_)) {
            self.details_config.menu = None;
        }
        if !matches!(action, Action::Browser(_)) {
            self.browser.config.popup = None;
        }
        self.actor_search.open = action == Action::OutlinerHistory && !self.actor_search.open;
        self.menu_pending = None;
        self.show_tooltips = false;
        self.menu_hover = None;
        self.menu_focus = None;
        self.menu_opened.clear();
        let open = self.menu.take();
        let child = self.submenu.take();
        let anchor = self.menu_origin.take();
        self.error = None;
        if self.session.is_some()
            && matches!(
                action,
                Action::Remove
                    | Action::Move(..)
                    | Action::Spawn(_)
                    | Action::Duplicate
                    | Action::Axis(_)
            )
        {
            self.error =
                Some("The partition inspector is read-only. Return to the level to edit.".into());
            return;
        }
        let row = self.selected;
        match action {
            Action::Log(ELogAction::Dock) => {
                self.status_bar.log.menu = None;
                self.status_bar.log.open = false;
                self.layout.tabs.show(Panel::OutputLog, true);
                self.layout_dirty = true;
                self.status_bar.log.input.focused = true;
            }
            Action::Log(cmd) => self.status_bar.log.execute(cmd),
            Action::OutputLog => {
                self.status_bar.log.docked = self.layout.tabs.visible(Panel::OutputLog);
                self.status_bar.log.open = !self.status_bar.log.open;
                self.status_bar.log.input.focused = self.status_bar.log.open;
            }
            Action::CompleteCommand(name) => {
                self.status_bar.log.input.set_text(name);
                self.status_bar.log.input.focused = true;
            }
            Action::ClearLog => self.status_bar.log.clear(),
            Action::Console | Action::LogConsole | Action::ClearCommand => {
                if action == Action::Console && self.status_bar.log.open {
                    self.dismiss_drawers();
                }
                if action == Action::ClearCommand {
                    self.status_bar.log.input.clear();
                }
                self.status_bar.log.input.focused = true;
            }
            Action::StatUnit => self.unit_stats.toggle(),
            Action::PlatformInfo => {
                self.status_bar.log.open = true;
                let locale = slate_core::FTextLocalizationManager::current()
                    .map_or("en", |m| m.culture.name.as_str());
                if let Some(scene) = &self.world.geometry {
                    let components = scene.components.iter().flatten();
                    let meshes = components.clone().count();
                    let materials = components.filter(|m| m.resource().is_some()).count();
                    tracing::info!(target:"Platform",meshes,materials,triangles=scene.triangles(),"Viewport geometry");
                }
                tracing::info!(target:"Platform",os=std::env::consts::OS,arch=std::env::consts::ARCH,rhi=%self.backend,locale,"Editor platform");
                tracing::info!(target:"Platform",packages=self.assets().len(),map=?self.world.map_name,actors=self.world.actors.len(),"Project content");
            }
            Action::Shortcuts => {
                self.status_bar.log.open = true;
                tracing::info!(target:"Help","F: frame selection    G: game view    Ctrl+R: realtime    F11: viewport preview    Esc: close preview    Ctrl+Space: content drawer");
                tracing::info!(target:"Help","Drag: rotate view    Wheel: zoom    Enter: select search result    Up/Down: command history");
                tracing::info!(target:"Help","Commands: camera align, viewmode lit, viewmode unlit, viewmode lightingonly, show grid, show meshedges, select none");
            }
            Action::SelectNone => self.select_actor(None),
            Action::NextActor | Action::PreviousActor => {
                let rows = self.visible_actors();
                if !rows.is_empty() {
                    let current = rows.iter().position(|&i| Some(i) == self.selected);
                    let next = if action == Action::NextActor {
                        current.map_or(0, |i| (i + 1) % rows.len())
                    } else {
                        current.map_or(rows.len() - 1, |i| (i + rows.len() - 1) % rows.len())
                    };
                    self.select_actor(Some(rows[next]));
                }
            }
            Action::CreateFolder => self.create_folder(),
            Action::SelectFolder(id) => {
                self.select_actor(None);
                self.selection.folder = Some(id);
            }
            Action::Branch(item) => {
                self.hierarchy.toggle(item);
                self.scroll.reveal = None;
            }
            Action::BranchVisibility(item) => {
                self.change_eye(item, None);
            }
            Action::ToggleSelectedHierarchyVisibility
            | Action::ShowSelectedHierarchy
            | Action::ShowAll
            | Action::ShowSelected
            | Action::HideSelected => self.change_selection_visibility(action),
            Action::Collapse => self.collapsed = !self.collapsed,
            Action::ExpandHierarchy(expanded) => {
                self.collapsed = !expanded;
                self.hierarchy.set_expanded(expanded);
                self.scroll = Default::default();
            }
            Action::StackHierarchy => self.stack_headers = !self.stack_headers,
            Action::SelectedOnly => {
                self.selected_only = !self.selected_only;
                self.scroll = Default::default();
            }
            Action::DrawableOnly => {
                self.drawable_only = !self.drawable_only;
                self.scroll = Default::default();
            }
            Action::OutlinerHistory => {}
            Action::RecallOutliner(index) => {
                self.actor_search.recall(index);
                self.scroll = Default::default();
            }
            Action::OutlinerSearch | Action::ClearOutliner => {
                self.actor_search.input.focused = !self.preview
                    && (0..3).any(|i| self.layout.tabs.active(i) == Some(Panel::Outliner));
                if action == Action::ClearOutliner {
                    self.actor_search.input.clear();
                    self.scroll = Default::default();
                }
            }
            Action::Search | Action::ClearSearch => {
                self.browser.search.focused = !self.browser.shapes
                    && !self.preview
                    && (self.status_bar.content_open
                        || (0..3).any(|i| self.layout.tabs.active(i) == Some(Panel::Content)));
                if action == Action::ClearSearch {
                    self.browser.search.clear();
                    self.refilter();
                }
            }
            Action::SubMenu(n) => {
                self.menu = open;
                self.menu_origin = anchor;
                self.summon(Some(n), Instant::now());
            }
            Action::ProjectDirectory => {
                if let Some(path) = self.project_file.as_ref().and_then(|p| p.parent())
                    && let Err(e) = std::process::Command::new("explorer.exe").arg(path).spawn()
                {
                    self.error = Some(format!("Open project directory: {e}"));
                }
            }
            Action::FavoriteLevel(index) => {
                if let Some(asset) = self.registry.assets.get(index)
                    && asset.class == "World"
                    && !self.favorite_levels.remove(&asset.package_name)
                {
                    self.favorite_levels.insert(asset.package_name.clone());
                }
            }
            Action::MenuSearch | Action::ClearMenuSearch => {
                self.menu = open;
                self.menu_origin = anchor;
                self.menu_search.focused = true;
                if action == Action::ClearMenuSearch {
                    self.menu_search.clear();
                    self.menu_query_changed();
                }
            }
            Action::Menu(n) => {
                self.menu = Some(n).filter(|v| Some(*v) != open);
                self.menu_search = Default::default();
                self.menu_start = 0;
                if matches!(
                    n,
                    Self::LEVEL_PICKER | Self::ASSET_PICKER | Self::MATERIAL_PICKER
                ) {
                    self.menu_origin = anchor;
                    self.menu_search.focused = true;
                }
                self.actor_menu_start = self.selected.unwrap_or_default().saturating_sub(3);
            }
            Action::PickMaterial(slot) => {
                self.material_target = self.material_selection(slot);
                if self.material_target.is_some() && open != Some(Self::MATERIAL_PICKER) {
                    self.menu = Some(Self::MATERIAL_PICKER);
                    self.menu_search = Default::default();
                    self.menu_start = 0;
                    self.menu_search.focused = true;
                }
            }
            Action::ResetMaterial(slot) => {
                if let Some((actors, slot)) = self.material_selection(slot) {
                    self.change_material(&actors, EMaterialTarget::Matching(slot), None);
                }
            }
            Action::AssignMaterial(asset) => {
                if open == Some(Self::MATERIAL_PICKER)
                    && let Some((actors, slot)) = self.material_target.take()
                {
                    self.change_material(&actors, EMaterialTarget::Matching(slot), Some(asset));
                }
            }
            Action::Select(i) => self.select_actor(Some(i)),
            Action::Persona(action) => {
                if let Some(skeleton) = &mut self.skeleton {
                    skeleton.execute(action)
                }
            }
            Action::Texture(channel) => {
                if let Some(editor) = &mut self.texture {
                    editor.channel = channel;
                }
            }
            Action::Material(action) => {
                if let Some(editor) = &mut self.material {
                    editor.execute(action);
                }
            }
            Action::BrowseLevel => {
                if let Err(e) = self.browse_level() {
                    self.error = Some(e);
                }
            }
            Action::PreviewSound(i) => {
                let Some((path, cue)) = self
                    .assets()
                    .get(i)
                    .filter(|a| matches!(a.class.as_str(), "SoundWave" | "SoundCue"))
                    .map(|a| (a.path.clone(), a.class == "SoundCue"))
                else {
                    self.error = Some(format!("Invalid sound asset {i}"));
                    return;
                };
                if let Err(e) = self.sound.toggle(i, &path, cue, |package| {
                    let mounts = self.mounts.as_ref().ok_or("No project sound mounts")?;
                    mounts
                        .resolve(package)
                        .map_err(|e| format!("Resolve {package}: {e}"))
                }) {
                    self.error = Some(format!("Preview sound: {e}"))
                }
            }
            Action::FolderTile(i) => {
                self.browser.synced_asset = None;
                self.browser.folder = Some(i);
            }
            Action::Asset(i) => {
                self.browser.folder = None;
                if self.browser.synced_asset.is_some() {
                    self.browser.synced_asset = Some(i);
                }
                if let Err(e) = self.activate(i) {
                    self.error = Some(e);
                }
            }
            Action::ReturnToLevel => self.restore(),
            Action::SourceMesh => {
                if let Err(e) = self.toggle_mesh(EMeshView::Source) {
                    self.error = Some(e);
                }
            }
            Action::Collision => {
                if let Err(e) = self.toggle_mesh(EMeshView::Collision) {
                    self.error = Some(e);
                }
            }
            Action::SwitchBounds => {
                if let Some(p) = &self.world.partition {
                    match self
                        .world
                        .set_runtime_bounds(if self.world.geometry.is_some() {
                            p.runtime_bounds
                        } else {
                            !p.runtime_bounds
                        }) {
                        Ok(()) => self.reset_view(),
                        Err(e) => self.error = Some(format!("Failed to change bounds: {e}")),
                    }
                }
            }
            Action::ToggleRealtime => {
                if !self.realtime_overridden() {
                    self.camera.realtime ^= true;
                }
            }
            Action::ToggleScreenPercentage | Action::ScreenPercentage => {
                if action == Action::ToggleScreenPercentage && self.supports_resolution_fraction() {
                    self.camera.preview_resolution ^= true;
                }
                self.menu = open;
                self.menu_origin = anchor;
                self.submenu = child;
            }
            Action::DisableRealtimeOverride => self.remote_realtime_override = false,
            Action::LinkOrthographicViewports => {
                self.grids.linked_orthographic_viewports =
                    !self.grids.linked_orthographic_viewports;
            }
            Action::OrthoZoomToCursor => {
                self.grids.center_zoom_around_cursor = !self.grids.center_zoom_around_cursor;
            }
            Action::GameView => self.camera.set_game_view(!self.camera.game_view),
            Action::Projection(view) => {
                self.panes.changed[self.panes.active] = true;
                if view != ELevelViewportType::Perspective {
                    self.camera.set_game_view(false);
                }
                self.camera.projection = view;
                self.reset_view();
            }
            Action::FrameSelection => self.focus_selection(false),
            Action::Shapes(shapes) => {
                if shapes {
                    self.restore();
                } else {
                    self.browser
                        .paths
                        .apply(content_browser::PathAction::Visit(0));
                    self.refilter();
                }
                self.browser.shapes = shapes;
            }
            Action::Browser(cmd) => self.browser_command(cmd),
            Action::Path(cmd) => {
                self.browser.config.project_closed = false;
                if matches!(cmd, PathAction::Visit(_) | PathAction::History(_)) {
                    self.browser.config.all_closed = false;
                    self.browser.config.content_closed = false;
                }
                if self.browser.paths.apply(cmd) {
                    self.browser.shapes = false;
                    self.refilter();
                }
            }
            Action::Detail(cmd) => self.detail_action(cmd),
            Action::ToggleComponentTree => {
                self.component_tree_collapsed = !self.component_tree_collapsed;
                self.detail_offset = 0;
            }
            Action::Mobility(value) => {
                if let (Some(i), []) = self.detail_selection()
                    && let Err(e) = self.transactions.set_mobility(&mut self.world, i, value)
                {
                    self.error = Some(format!("Set component mobility: {e}"));
                }
            }
            Action::Toggle(i) => {
                if let Some(visible) = self.world.visibility(i) {
                    self.world.set_visibility(i, !visible);
                }
            }
            Action::Move(axis, d) => {
                if let Some(i) = row
                    && let Some(v) = self.world.actors[i].location.get_mut(axis)
                {
                    *v += d as f32;
                }
            }
            Action::Spawn(kind) => self.spawn(kind),
            Action::Duplicate => {
                if let Some(i) = row {
                    let actor = self.world.actors[i].clone();
                    let mut p = actor.location;
                    p[0] += actor.size[0] + 15.;
                    let id = self.world.spawn_box(&actor.label, p, actor.size);
                    self.select_actor(Some(id));
                }
            }
            Action::Remove => {
                if let Some(i) = self.selected.take() {
                    self.locked_details.clear();
                    self.world.remove_actor(i);
                    self.transactions = Default::default();
                    self.selection = Default::default();
                    self.scroll.reveal = None;
                }
            }
            Action::Tab(tab) => self.layout.tabs.show(tab, true),
            Action::Close(tab) => self.layout.tabs.show(tab, false),
            Action::ResetLayout => {
                self.layout = if self.project.is_some() {
                    layout::LevelLayout::project()
                } else {
                    Default::default()
                }
            }
            Action::Resize(_) | Action::ResizeColumn(_) => {}
            Action::ContentDrawer => {
                if !self.preview && !self.home.active && !self.immersive() {
                    self.set_content_drawer(!self.status_bar.content_open);
                }
            }
            Action::DockInLayout => {
                if self.status_bar.content_open {
                    self.other_browser = Some(self.browser.clone());
                    self.set_content_drawer(false);
                    self.layout.tabs.show(Panel::Content, true);
                    self.layout_dirty = true;
                }
            }
            Action::DrawerSurface | Action::ResizeDrawer => {}
            Action::Drawer => {
                let active = (0..3).any(|i| self.layout.tabs.active(i) == Some(Panel::Content));
                self.layout.tabs.show(Panel::Content, !active);
            }
            Action::ViewportConfig(config) => {
                if let Err(e) = self.set_viewport_config(config) {
                    self.error = Some(e);
                }
            }
            Action::ViewportTab(open) => {
                self.layout_dirty |= self.layout.viewport_open != open;
                self.layout.viewport_open = open;
                self.home.active = false;
            }
            Action::HidePanelTabs(panel, hidden) => {
                if let Some(stack) = self
                    .layout
                    .tabs
                    .stacks
                    .iter_mut()
                    .find(|s| s.foreground() == Some(panel))
                {
                    let was = stack.hidden();
                    stack.set_hidden(hidden);
                    self.layout_dirty |= was != stack.hidden();
                }
            }
            Action::HideViewportTabs(hidden) => {
                self.layout.hide_viewport_tabs = hidden;
                self.layout_dirty = true;
            }
            Action::ToggleMaximize => self.toggle_maximize(),
            Action::Sidebar => {
                let both = [Panel::Outliner, Panel::Details];
                let open = !both.iter().all(|&t| self.layout.tabs.visible(t));
                for tab in both {
                    self.layout.tabs.show(tab, open);
                }
            }
            Action::Undo | Action::Redo => {
                if let Err(e) = self
                    .transactions
                    .apply(&mut self.world, action == Action::Redo)
                {
                    self.error = Some(format!("History failed: {e}"));
                } else {
                    self.hierarchy.rebuild(&self.world);
                    if let Some(id) = self.selection.folder
                        && !self
                            .world
                            .partition
                            .as_ref()
                            .is_some_and(|p| p.folders.contains_key(&id))
                    {
                        self.selection.folder = None;
                        self.scroll.reveal = None;
                    }
                }
            }
            Action::SetBookmark(index, bounds) => {
                let view = self.view(bounds.width(), bounds.height());
                if !view.parallel
                    && let Some(slot) = self.world.bookmarks.get_mut(index)
                {
                    let rotation = self.camera.pose.map_or_else(
                        || {
                            [
                                view.forward[2].clamp(-1., 1.).asin().to_degrees(),
                                view.forward[1].atan2(view.forward[0]).to_degrees(),
                                0.,
                            ]
                        },
                        |p| p.cam_rotation,
                    );
                    self.world.modified |= self.transactions.bookmark(
                        index,
                        slot,
                        Some(ue_engine::UBookMark {
                            location: view.origin,
                            rotation,
                        }),
                    );
                    tracing::info!(index,location=?view.origin,"Set viewport bookmark");
                }
            }
            Action::CompactBookmarks | Action::ClearAllBookmarks => self
                .transactions
                .manage_bookmarks(&mut self.world, action == Action::CompactBookmarks),
            Action::ClearBookmark(index) => {
                if let Some(slot) = self.world.bookmarks.get_mut(index) {
                    self.world.modified |= self.transactions.bookmark(index, slot, None);
                }
            }
            Action::JumpBookmark(index) => {
                if let Some(Some(mark)) = self.world.bookmarks.get(index).copied() {
                    self.camera.projection = ELevelViewportType::Perspective;
                    self.reset_view();
                    self.camera.pose = Some(ue_engine::FLevelViewportInfo {
                        cam_position: mark.location,
                        cam_rotation: mark.rotation,
                    });
                    tracing::info!(index,location=?mark.location,"Restored viewport bookmark");
                }
            }
            Action::HomeTab if self.project.is_some() => {
                self.home.active = true;
                self.home.error = None;
            }
            Action::HomeTab => {}
            Action::Home(cmd) => {
                if let Err(e) = self.home.execute(cmd) {
                    self.home.error = Some(e);
                }
            }
            Action::LevelTab => self.home.active = false,
            Action::OpenRecent(0) if self.project.is_some() => self.home.active = false,
            Action::OpenRecent(index) => {
                self.home.request = self.home.project(index).map(std::path::Path::to_owned);
            }
            Action::ResetView => self.reset_view(),
            Action::Grid => self.camera.flags.grid ^= true,
            Action::Fog => self.camera.flags.fog ^= true,
            Action::Vignette => self.camera.flags.vignette ^= true,
            Action::SpriteCategory(category) => {
                self.camera.sprite_visibility[category as usize] ^= true
            }
            Action::AllSprites(show) => self.camera.sprite_visibility.fill(show),
            Action::Cameras => self.camera.flags.cameras ^= true,
            Action::BillboardSprites => self.camera.flags.billboard_sprites ^= true,
            Action::ViewMode(ue_engine::EViewModeIndex::BrushWireframe)
                if !self.wireframe_supported =>
            {
                self.error = Some("Wireframe requires mounted engine shaders".into());
            }
            Action::ViewMode(mode) => self.camera.mode = mode,
            Action::VisualizeBuffer(channel) => {
                self.camera.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
                self.camera.buffer = channel;
            }
            Action::SpeedSlider => self.menu = open,
            Action::SpeedReset => {
                self.camera.speed = Default::default();
                self.menu = open;
            }
            Action::SortOutliner(column) => {
                self.hierarchy.sort(&self.world, column);
                self.scroll = Default::default();
            }
            Action::ScrollBar(_) | Action::PropertyAsset(_) => {}
            Action::ActorName => self.name_edit.selected = true,
            Action::OutlinerName => {}
            Action::LockDetails => self.toggle_details_lock(),
            Action::EditNumber(f, a) => self.edit_number(f, a),
            Action::DetailSearch | Action::ClearDetailSearch => {
                self.detail_search.focused = !self.preview
                    && self.detail_selection().0.is_some()
                    && self.asset.is_none()
                    && self.world.partition.is_some()
                    && (0..3).any(|i| self.layout.tabs.active(i) == Some(Panel::Details));
                if action == Action::ClearDetailSearch {
                    self.detail_search.clear();
                    self.details_changed();
                }
            }
            Action::DetailCategory(key) if self.filtering_details() => {
                self.filtered_expansion.toggle(key)
            }
            Action::DetailCategory(key) => self.detail_expansion.toggle(key),
            Action::PreserveScaleRatio => {
                self.preserve_scale_ratio = !self.preserve_scale_ratio;
                if let Err(e) = self.save_scale_lock() {
                    self.error = Some(e);
                }
            }
            Action::Widget(mode) => self.camera.widget.mode = mode,
            Action::LocalAxes => self.camera.widget.local = !self.camera.widget.local,
            Action::PickGridActor => self.camera.alignment.picking = true,
            Action::ToggleGridAlignment => self.camera.alignment.enabled ^= true,
            Action::SnapSurface => self.camera.widget.surface.enabled ^= true,
            Action::RotateToNormal => {
                self.camera.widget.surface.rotate ^= true;
                self.menu = open;
                self.submenu = child;
            }
            Action::FieldOfView | Action::SurfaceOffset | Action::ScreenDrag => self.menu = open,
            Action::Snap(i) => {
                if let Some(flag) = self.grids.enabled.get_mut(i) {
                    *flag = !*flag;
                    if let Err(e) = self.update_grid(i) {
                        self.error = Some(e);
                    }
                }
            }
            Action::SnapSize(i, n) => {
                self.grids.select(i, n);
                if let Err(e) = self.update_grid(if i == 3 { 1 } else { i }) {
                    self.error = Some(e);
                }
            }
            Action::GameExposure => {
                self.camera.fixed_exposure = !self.camera.fixed_exposure;
                self.menu = open.filter(|&m| m == 10);
            }
            Action::ExposureStep(delta) => {
                self.camera.fixed_exposure = true;
                self.camera.ev100 = (self.camera.ev100 + f32::from(delta) * 0.5).clamp(-10., 20.);
                self.menu = open.filter(|&m| m == 10);
            }
            Action::MeshEdges => self.camera.flags.mesh_edges ^= true,
            Action::New => {
                self.restore();
                self.locked_details.clear();
                self.world = UWorld::basic();
                self.transactions = Default::default();
                self.select_actor(Some(1));
                self.camera = Camera::default();
                self.panes = Default::default();
                self.grids.apply(&mut self.camera.widget);
                self.scroll = Default::default();
            }
            Action::Dismiss => self.camera.alignment.picking = false,
            Action::Preview => self.preview = !self.preview,
            Action::PlayLocation(camera) => {
                if self.play_state == EPlaySessionState::Idle && (camera || self.has_player_start())
                {
                    self.camera_start = camera;
                    let value = if camera {
                        "PlayLocation_CurrentCameraLocation"
                    } else {
                        "PlayLocation_DefaultPlayerStart"
                    };
                    if let Err(e) = self.save_play_setting("LastExecutedPlayModeLocation", value) {
                        self.error = Some(e);
                    }
                }
            }
            Action::PlayInViewport | Action::Simulate => {
                if self.play_state == EPlaySessionState::Idle
                    && self.project_file.is_some()
                    && self.layout.viewport_open
                    && !self.home.active
                    && !self.preview
                {
                    self.simulating = action == Action::Simulate;
                    if self.simulate_last != self.simulating {
                        self.simulate_last = self.simulating;
                        let value = if self.simulating {
                            "PlayMode_Simulate"
                        } else {
                            "PlayMode_InViewPort"
                        };
                        if let Err(e) = self.save_play_setting("LastExecutedPlayModeType", value) {
                            self.error = Some(e);
                        }
                    }
                    self.play_state = EPlaySessionState::Requested;
                }
            }
            Action::PossessEjectPlayer => {
                if self.play_state.active() {
                    self.stop_flight();
                    self.simulating = !self.simulating;
                    self.play_notification(if self.simulating {
                        "EjectFromPlayer"
                    } else {
                        "PossessPlayer"
                    });
                    if self.simulating {
                        self.enter_simulation()
                    }
                }
            }
            Action::PausePlaySession => {
                if self.play_state == EPlaySessionState::Playing {
                    self.play_state = EPlaySessionState::Paused
                }
            }
            Action::ResumePlaySession => {
                if self.play_state == EPlaySessionState::Paused {
                    self.play_state = EPlaySessionState::Playing
                }
            }
            Action::SingleFrameAdvance => {
                if self.play_state == EPlaySessionState::Paused {
                    self.play_state = EPlaySessionState::Step
                }
            }
            Action::StopPlaySession => {
                if self.play_state.active() {
                    self.play_notification(if self.simulating {
                        "EndSimulate"
                    } else {
                        "EndPlayInEditor"
                    });
                }
                self.play_state = EPlaySessionState::Idle;
                self.play_camera = None;
                self.simulating = false;
                if let Some(camera) = self.saved_editor_camera.take() {
                    self.camera = *camera
                }
            }
            Action::Axis(_)
            | Action::Scrub(..)
            | Action::Orbit
            | Action::Exit
            | Action::Minimize
            | Action::Maximize
            | Action::ProjectBadge
            | Action::CopyProjectName
            | Action::DragWindow => {}
        }
        self.layout_dirty |= matches!(
            action,
            Action::Tab(_)
                | Action::Close(_)
                | Action::Drawer
                | Action::ResetLayout
                | Action::Sidebar
        );
    }

    /// Place a primitive with its bottom on the construction plane.
    fn spawn(&mut self, kind: usize) {
        self.asset = None;
        self.material = None;
        self.texture = None;
        self.skeleton = None;
        let (name, size) = match kind {
            1 => ("Column", [60., 60., 220.]),
            2 => ("Platform", [240., 160., 24.]),
            _ => ("Cube", [100., 100., 100.]),
        };
        let index = self.world.actors.len() as i32;
        let p = [
            ((index % 5) - 1) as f32 * 140.,
            (index / 5) as f32 * 160.,
            size[2] * 0.5,
        ];
        let id = self.world.spawn_box(name, p, size);
        self.select_actor(Some(id));
    }

    /// Apply Shift to descendants and Control to the other selected tree rows.
    pub fn click_expander(&mut self, action: Action, shift: bool, control: bool) {
        match action {
            Action::Collapse if shift => self.execute(Action::ExpandHierarchy(self.collapsed)),
            Action::Branch(item) if control || shift => {
                let mut selected = Vec::new();
                if control && !shift {
                    selected.extend(
                        self.selection
                            .earlier
                            .iter()
                            .copied()
                            .chain(self.selected)
                            .map(Item::Actor),
                    );
                }
                self.hierarchy.expand_click(item, shift, &selected);
                self.scroll.reveal = None;
            }
            _ => self.execute(action),
        }
    }

    /// Route double clicks on the tree body while leaving inline editors and gutters alone.
    pub fn double_click_outliner(&mut self, action: Action) -> bool {
        match action {
            Action::SelectFolder(id) => {
                self.execute(Action::SelectFolder(id));
                self.execute(Action::Branch(Item::Folder(id)));
            }
            Action::Select(index) => {
                if self.selected != Some(index) && !self.selection.earlier.contains(&index) {
                    self.select_actor(Some(index));
                }
                self.focus_selection(true);
            }
            _ => return false,
        }
        true
    }

    /// Frame all level cameras for tree double clicks and only linked views for keyboard focus.
    fn focus_selection(&mut self, all: bool) {
        let rows = self.selection.earlier.iter().copied().chain(self.selected);
        let Some((center, size)) = self.world.frame_actors(rows) else {
            return;
        };
        let radius = (0.5 * size.iter().map(|axis| axis * axis).sum::<f32>().sqrt()).max(10.);
        let linked = self.grids.linked_orthographic_viewports
            && self.camera.projection != ELevelViewportType::Perspective;
        let minimum = self.grids.minimum_orthographic_zoom;
        Self::frame_camera(&mut self.camera, center, radius, minimum);
        for &index in self.panes.config.slots() {
            let camera = &mut self.panes.cameras[index];
            if index != self.panes.active
                && (all || linked && camera.projection != ELevelViewportType::Perspective)
            {
                Self::frame_camera(camera, center, radius, minimum);
            }
        }
    }

    /// Fit the combined selection sphere using the camera's own rotation and lens.
    fn frame_camera(camera: &mut Camera, center: [f32; 3], radius: f32, minimum: f32) {
        camera.offset = [0.; 3];
        camera.controller.reset();
        if camera.projection == ELevelViewportType::Perspective {
            let half_fov = camera.fov_angle.to_radians() * 0.5;
            let distance = radius * camera.aspect.get().max(1.) / half_fov.tan();
            if let Some(pose) = &mut camera.pose {
                let [pitch, yaw, _] = pose.cam_rotation.map(f32::to_radians);
                let forward = [
                    pitch.cos() * yaw.cos(),
                    pitch.cos() * yaw.sin(),
                    pitch.sin(),
                ];
                pose.cam_position = std::array::from_fn(|i| center[i] - forward[i] * distance);
            } else {
                camera.focus = Some((center, distance));
            }
        } else {
            let zoom = (radius * 30.).clamp(minimum, 1e25);
            camera.ortho = Some((center, 7500. / zoom));
        }
    }

    /// Translate in the active orthographic view plane.
    fn move_ortho(&mut self, view: &ue_engine::FSceneView, x: f32, y: f32, focal: f32) {
        let center = self
            .camera
            .ortho
            .map(|state| state.0)
            .or_else(|| self.camera.frame.map(|frame| frame.0))
            .unwrap_or_default();
        let location = std::array::from_fn(|i| center[i] + view.right[i] * x - view.up[i] * y);
        self.set_ortho(location, focal);
    }

    /// Copy the active center and scale to other linked orthographic cameras.
    fn set_ortho(&mut self, location: [f32; 3], focal: f32) {
        self.camera.ortho = Some((location, focal));
        if self.grids.linked_orthographic_viewports {
            for &index in self.panes.config.slots() {
                let camera = &mut self.panes.cameras[index];
                if index != self.panes.active
                    && camera.projection != ELevelViewportType::Perspective
                {
                    camera.ortho = self.camera.ortho;
                }
            }
        }
    }

    /// Orbit the camera or pan in the active orthographic basis.
    pub fn orbit(&mut self, view: &ue_engine::FSceneView, dx: i32, dy: i32) {
        if view.parallel {
            self.move_ortho(
                view,
                -(dx as f32) / view.focal,
                -(dy as f32) / view.focal,
                view.focal,
            );
            return;
        }
        if let Some(pose) = &mut self.camera.pose {
            pose.cam_rotation[1] = (pose.cam_rotation[1] + dx as f32 * 0.25).rem_euclid(360.);
            pose.cam_rotation[0] = (pose.cam_rotation[0] - dy as f32 * 0.25).clamp(-89.9, 89.9);
            return;
        }
        self.camera.yaw += dx as f32 * 0.008;
        self.camera.tilt = (self.camera.tilt + dy as f32 * 0.005).clamp(0.08, 1.5);
    }

    /// Translate the current camera without changing the perspective pivot or FOV.
    fn translate_camera(&mut self, delta: [f32; 3]) {
        for (offset, d) in self.camera.offset.iter_mut().zip(delta) {
            *offset += d;
        }
    }

    /// Rotate around the eye or pan along the camera plane at the selected depth.
    pub fn navigate(&mut self, bounds: Rect, dx: i32, dy: i32, pan: bool) {
        let view = self.view(bounds.width(), bounds.height());
        if view.parallel {
            self.orbit(&view, dx, dy);
            return;
        }
        if pan {
            let target = self
                .selected
                .and_then(|i| self.world.actors.get(i))
                .map_or([0.; 3], |a| a.location);
            let depth = (0..3)
                .map(|i| (target[i] - view.origin[i]) * view.forward[i])
                .sum::<f32>()
                .abs()
                .max(1.);
            self.translate_camera(std::array::from_fn(|i| {
                (view.up[i] * dy as f32 - view.right[i] * dx as f32) * depth / view.focal
            }));
        } else if self.camera.pose.is_some() {
            self.orbit(&view, dx, dy);
        } else {
            self.camera.yaw += dx as f32 * 0.25_f32.to_radians();
            self.camera.tilt =
                (self.camera.tilt + dy as f32 * 0.25_f32.to_radians()).clamp(-1.569, 1.569);
            let after = self.view(bounds.width(), bounds.height());
            self.translate_camera(std::array::from_fn(|i| view.origin[i] - after.origin[i]));
        }
    }

    /// Apply held keyboard input only in a perspective viewport.
    pub fn flight_key(&mut self, key: usize, down: bool) -> bool {
        self.camera.projection == ELevelViewportType::Perspective
            && self.camera.controller.key(key, down)
    }

    /// Integrate one viewport frame and report whether continued movement needs a redraw.
    pub fn fly(&mut self, bounds: Rect, seconds: f32) -> bool {
        if !self.camera.controller.active() {
            return false;
        }
        let view = self.view(bounds.width(), bounds.height());
        let delta = self.camera.controller.step(
            view.forward,
            view.right,
            seconds,
            self.camera.speed.current(),
        );
        self.translate_camera(delta);
        self.camera.controller.active()
    }

    /// Adjust flight speed independently of lens zoom.
    pub fn flight_speed(&mut self, steps: f32) {
        self.camera.speed.scroll(steps);
    }

    /// Expose the current camera speed to viewport controls.
    pub fn camera_speed(&self) -> f32 {
        self.camera.speed.current()
    }

    /// Track a captured speed slider, including drags beyond either endpoint.
    pub fn slide_speed(&mut self, width: i32, dx: i32) {
        if dx != 0 {
            let fraction = self.camera.speed.relative_ui() + dx as f32 / width.max(100) as f32;
            self.camera.speed.set_relative_ui(fraction);
        }
    }

    /// Clear held keys and residual motion on drag cancellation.
    pub fn stop_flight(&mut self) {
        self.camera.controller.reset();
    }

    /// Dolly along the view axis or change orthographic scale around the chosen anchor.
    pub fn zoom(&mut self, view: &ue_engine::FSceneView, cursor: Option<Point>, steps: f32) {
        if !view.parallel {
            let distance = self.grids.dolly_distance() * steps;
            self.translate_camera(view.forward.map(|axis| axis * distance));
            return;
        }
        let units = 500. * 15.;
        let old_zoom = units / view.focal;
        let new_zoom =
            (old_zoom * 1.125_f32.powf(-steps)).clamp(self.grids.minimum_orthographic_zoom, 1e25);
        let delta = (old_zoom - new_zoom) / units;
        let center = [
            view.rect.min.x + view.rect.width() / 2,
            view.rect.min.y + view.rect.height() / 2,
        ];
        let anchor = cursor
            .filter(|_| self.grids.center_zoom_around_cursor)
            .map_or(center, |point| [point.x, point.y]);
        self.move_ortho(
            view,
            (anchor[0] as f32 - view.center[0]) * delta,
            (anchor[1] as f32 - view.center[1]) * delta,
            units / new_zoom,
        );
    }

    /// Move the simulation camera to the current player view without retaining camera roll.
    pub fn enter_simulation(&mut self) {
        let Some(mut pose) = self.play_camera else {
            return;
        };
        if self.saved_editor_camera.is_none() {
            self.saved_editor_camera = Some(Box::new(std::mem::take(&mut self.camera)));
            self.grids.apply(&mut self.camera.widget);
        }
        pose.cam_rotation[2] = 0.;
        self.camera.pose = Some(pose);
        self.camera.offset = [0.; 3];
        self.camera.focus = None;
        self.camera.zoom = 1.;
        self.camera.projection = ELevelViewportType::Perspective;
    }

    /// Keep project viewports interactive while the surrounding docks are hidden.
    pub fn immersive(&self) -> bool {
        self.preview && self.project.is_some()
    }

    /// Share the exact dock geometry with picking and the scene renderer.
    pub fn view(&self, width: i32, height: i32) -> ue_engine::FSceneView {
        let mut view = self.active_view(width, height);
        view.near_clip_plane = self.near_clip_plane;
        view
    }

    /// Build the active camera before applying project projection settings.
    fn active_view(&self, width: i32, height: i32) -> ue_engine::FSceneView {
        if !self.simulating
            && let Some(pose) = self.play_camera
        {
            let mut view =
                ue_engine::FSceneView::orbit(self.active_pane(width, height).1, 0., 0., 1.);
            view.perspective(pose, 1.);
            view.grid = false;
            view.post_process = self
                .world
                .post_process_settings(view.origin, self.post_process.clone());
            return view;
        }
        if self.preview && !self.immersive() {
            let mut view = self.camera.view(Rect::new(0, 0, width, height), None);
            view.sprite_visibility = None;
            view.post_process = self.view_settings(&self.camera, view.origin);
            return view;
        }
        let mut scene = self
            .camera
            .view(self.active_pane(width, height).1, self.selected);
        if !self.camera.game_view {
            scene
                .additional_selected
                .extend(self.selection.earlier.iter().copied());
        }
        scene.grid_interval = self.grids.interval();
        scene.grid_power_of_two = self.grids.power_of_two;
        scene.post_process = self.view_settings(&self.camera, scene.origin);
        if let Some(editor) = &self.material
            && let Some(panel) = self.panel_content(width, height, Panel::Details)
        {
            scene.material_preview = editor.scene(panel);
            scene.preview_program = editor.program().cloned();
            if self
                .world
                .geometry
                .as_ref()
                .is_some_and(|s| s.mode == EMeshView::Source)
            {
                scene.surface_override = editor.mesh_override();
            }
        }
        scene
    }

    /// Convert screen-space movement to a constrained world-axis translation.
    pub fn drag_axis(&mut self, width: i32, height: i32, axis: usize, dx: i32, dy: i32) {
        if self.session.is_some() {
            if let Err(e) = self.drag_partition(width, height, axis, dx, dy) {
                self.error = Some(e);
            }
            return;
        }
        let view = self.view(width, height);
        if let Some(i) = self.selected
            && axis < 3
        {
            let a = &mut self.world.actors[i];
            if view.parallel {
                a.location[axis] +=
                    (dx as f32 * view.right[axis] - dy as f32 * view.up[axis]) / view.focal;
                return;
            }
            let mut end = a.location;
            end[axis] += 10.;
            if let (Some(p), Some(q)) = (view.project(a.location), view.project(end)) {
                let x = (q.x - p.x) as f32;
                let y = (q.y - p.y) as f32;
                let scale = (x * x + y * y).max(1.);
                a.location[axis] += 10. * (dx as f32 * x + dy as f32 * y) / scale;
            }
        }
    }

    /// Abort a viewport or Details drag before it enters the transaction buffer.
    pub fn abort_tracking(&mut self) {
        self.spin = None;
        if let Err(e) = self.transactions.cancel(&mut self.world) {
            self.error = Some(format!("Failed to revert drag: {e}"));
        }
    }

    /// Finalize the current transform as one undoable edit.
    pub fn end_axis(&mut self) {
        self.spin = None;
        self.transactions.end(&mut self.world);
    }

    /// Reset snap accumulation after finalizing any previous gesture.
    pub fn begin_axis(&mut self) {
        self.end_axis();
        self.camera.widget.begin();
    }

    /// Update the server badge from a verified local endpoint.
    pub fn set_zen_ready(&mut self, ready: bool) {
        self.status_bar.zen_ready = ready;
    }

    /// Resolve performance settings in native engine, project and user order.
    pub fn apply_performance_settings(
        &mut self,
        remote: bool,
        project: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let mut layers = Vec::new();
        let mut settings = Vec::new();
        let mut defaults = Vec::new();
        let mut curves = Vec::new();
        if let Some(engine) = std::env::var_os("UE_ENGINE_DIR").filter(|p| !p.is_empty()) {
            let engine = std::path::PathBuf::from(engine);
            curves.push(engine.join("Config/BaseEngine.ini"));
            defaults.push(engine.join("Config/BaseEditor.ini"));
            settings.push(engine.join("Config/BaseEditorSettings.ini"));
            settings.push(engine.join("Saved/Config/WindowsEditor/EditorSettings.ini"));
        }
        if let Some(dir) = project.and_then(|path| path.parent()) {
            curves.push(dir.join("Config/DefaultEngine.ini"));
            defaults.push(dir.join("Config/DefaultEditor.ini"));
            settings.push(dir.join("Config/DefaultEditorSettings.ini"));
            settings.push(dir.join("Saved/Config/WindowsEditor/EditorSettings.ini"));
        }
        let mut resolution =
            ue_engine::screen_percentage::FStaticResolutionFractionHeuristic::default();
        for path in curves {
            if let Some(config) = ue_core::config::FConfigFile::optional(&path)
                .map_err(|e| format!("Read {}: {e}", path.display()))?
            {
                resolution.apply_curve(&config).map_err(|e| {
                    format!(
                        "Load automatic viewport resolution from {}: {e}",
                        path.display()
                    )
                })?;
            }
        }
        settings.push(SHomeScreen::settings_path());
        for path in defaults.into_iter().chain(settings) {
            if let Some(file) = ue_core::config::FConfigFile::optional(&path)
                .map_err(|e| format!("Read performance settings {}: {e}", path.display()))?
            {
                layers.push(file);
            }
        }
        self.home.load_history(project, &layers);
        for user in [false, true] {
            resolution
                .apply_settings(&layers, user)
                .map_err(|e| format!("Load viewport performance settings: {e}"))?;
        }
        self.resolution = resolution;
        self.set_remote_session(remote, &layers);
        Ok(())
    }

    /// Apply the editor performance preference without changing the camera's saved choice.
    pub fn set_remote_session(&mut self, remote: bool, layers: &[ue_core::config::FConfigFile]) {
        self.remote_realtime_override = remote
            && layers
                .iter()
                .rev()
                .find_map(|file| {
                    file.get_bool(
                        "/Script/UnrealEd.EditorPerformanceSettings",
                        "bDisableRealtimeViewportsInRemoteSessions",
                    )
                })
                .unwrap_or(true);
    }

    /// Report whether a session policy currently owns the realtime toggle.
    pub fn realtime_overridden(&self) -> bool {
        self.remote_realtime_override
    }

    /// Request another scene frame only while the viewport can present it.
    pub fn realtime(&self) -> bool {
        if self.home.active {
            return false;
        }
        (self.layout.viewport_open || self.preview)
            && (self.camera.realtime
                || self.panes.split && self.panes.cameras.iter().any(|c| c.realtime))
            && !self.realtime_overridden()
    }

    /// Resolve the automatic scale only after Slate has converted the rectangle to device pixels.
    pub fn configure_resolution(&self, view: &mut ue_engine::FSceneView, dpi: f32) {
        let camera = if self.panes.split
            && !self.preview
            && !view.parallel
            && self.camera.projection != ELevelViewportType::Perspective
        {
            self.panes
                .cameras
                .iter()
                .find(|camera| camera.projection == ELevelViewportType::Perspective)
                .unwrap_or(&self.camera)
        } else {
            &self.camera
        };
        view.resolution_fraction = ((!camera.preview_resolution
            || camera.screen_percentage.is_none())
            && !view.mesh_edges
            && view.mode != ue_engine::EViewModeIndex::VisualizeBuffer)
            .then(|| {
                self.resolution.resolve(
                    [view.rect.width(), view.rect.height()],
                    dpi,
                    self.realtime(),
                )
            });
    }

    /// Buffer inspection and mesh edges require a native pixel grid.
    pub fn supports_resolution_fraction(&self) -> bool {
        !self.camera.flags.mesh_edges
            && self.camera.mode != ue_engine::EViewModeIndex::VisualizeBuffer
    }

    /// Start the first drag from the effective automatic percentage of this viewport.
    pub fn begin_resolution_drag(
        &mut self,
        bounds: Rect,
        transform: slate_core::FSlateLayoutTransform,
    ) {
        if self.camera.screen_percentage.is_none()
            && self.camera.preview_resolution
            && self.supports_resolution_fraction()
        {
            let mut view = self.view(bounds.width(), bounds.height());
            view.rect = transform.rect(view.rect);
            self.configure_resolution(&mut view, transform.scale());
            self.camera.screen_percentage =
                view.resolution_fraction.map(|v| (v * 100.).round() as u32);
        }
    }

    /// Scrub the viewport override within the scene view resolution limits.
    pub fn adjust_screen_percentage(&mut self, dx: i32) {
        if self.camera.preview_resolution && self.supports_resolution_fraction() {
            self.camera.screen_percentage = Some(
                self.camera
                    .screen_percentage
                    .unwrap_or(100)
                    .saturating_add_signed(dx)
                    .clamp(25, 200),
            );
        }
    }

    /// Scrub EV100 in tenths of a stop and switch to fixed exposure on movement.
    pub fn adjust_exposure(&mut self, dx: i32) {
        if dx != 0 {
            self.camera.fixed_exposure = true;
            self.camera.ev100 = (self.camera.ev100 + dx as f32 * 0.1).clamp(-10., 20.);
        }
    }

    /// Apply bounded spin-box motion to the horizontal perspective angle.
    pub fn adjust_fov(&mut self, dx: i32) {
        if self.camera.projection == ELevelViewportType::Perspective {
            let (min, max) = (5., 170.);
            self.camera.fov_angle =
                (self.camera.fov_angle + (max - min) * dx as f32 / 100.).clamp(min, max);
        }
    }

    /// Enable snapping as soon as its surface distance is adjusted.
    pub fn adjust_surface_offset(&mut self, dx: i32) {
        let surface = &mut self.camera.widget.surface;
        surface.offset = (surface.offset + f64::from(dx)).clamp(0., 1000.);
        surface.enabled = true;
    }

    /// Project each selected mesh from its pre-drag pose without hitting other dragged meshes.
    pub fn drag_screen(&mut self, width: i32, height: i32, dx: i32, dy: i32) {
        let (Some(i), Some(p)) = (self.selected, &self.world.partition) else {
            return;
        };
        if self.camera.widget.mode != EWidgetMode::Translate || self.world.geometry.is_none() {
            return;
        }
        let view = self.view(width, height);
        let pivot = self.transactions.start_pose(i, p.transforms[i]).translation;
        let delta = self.camera.widget.screen_delta(&view, pivot, dx, dy);
        let surface = self.camera.widget.surface;
        let mut poses = std::collections::BTreeMap::new();
        for j in self.selection.earlier.iter().copied().chain([i]) {
            let mut pose = self.transactions.start_pose(j, p.transforms[j]);
            pose.translation = std::array::from_fn(|axis| pose.translation[axis] + delta[axis]);
            if surface.enabled
                && delta != [0.; 3]
                && let Some(point) = view.project(pose.translation.map(|v| v as f32))
                && let Some((hit, normal)) = view.placement_surface(&self.world, point)
            {
                surface.align(&mut pose, hit, normal);
            }
            poses.insert(j, pose);
        }
        if let Err(e) = self.transactions.transform(&mut self.world, poses) {
            self.error = Some(format!("Screen translation failed: {e}"));
        }
    }

    /// Apply a session transform to the displayed instance and its picking geometry.
    fn drag_partition(
        &mut self,
        width: i32,
        height: i32,
        axis: usize,
        dx: i32,
        dy: i32,
    ) -> Result<(), String> {
        let Some(i) = self.selected else {
            return Ok(());
        };
        if axis >= 3
            || !(self.world.has_bounds(i)
                || self
                    .world
                    .partition
                    .as_ref()
                    .is_some_and(|p| p.has_editor_primitive(i)))
        {
            return Ok(());
        }
        let view = self.view(width, height);
        let pivot = self.world.pivot(i);
        let Some(p) = view.project(pivot) else {
            return Ok(());
        };
        let Some(old) = self.world.partition.as_ref().map(|p| p.transforms[i]) else {
            return Ok(());
        };
        let direction = self.camera.widget.axis(old, axis);
        let Some(q) = view.project(std::array::from_fn(|j| pivot[j] + direction[j] * 100.)) else {
            return Ok(());
        };
        let x = (q.x - p.x) as f32;
        let y = (q.y - p.y) as f32;
        let length = x.hypot(y);
        if length < 1. {
            return Ok(());
        }
        let pixels = (dx as f32 * x + dy as f32 * y) / length;
        let mut next = old;
        if self
            .camera
            .widget
            .drag(&mut next, axis, pixels * 100. / length, pixels)
        {
            let p = self
                .world
                .partition
                .as_ref()
                .ok_or("No active world partition")?;
            let mut poses = std::collections::BTreeMap::from([(i, next)]);
            for &j in &self.selection.earlier {
                let pose = p.transforms[j];
                poses.insert(j, self.camera.widget.follow_drag(old, next, pose));
            }
            self.transactions
                .transform(&mut self.world, poses)
                .map_err(|e| format!("Widget drag failed: {e}"))?;
        }
        Ok(())
    }

    /// Map displayed XYZ columns to translation, roll/pitch/yaw and scale.
    fn component(pose: &ue_core::transform::FTransform, field: usize, axis: usize) -> f64 {
        match field {
            0 => pose.translation[axis],
            1 => pose.rotation.rotator()[[2, 0, 1][axis]],
            _ => pose.scale[axis],
        }
    }

    /// Enter a numeric editor with either the shared value or a mixed selection.
    pub fn edit_number(&mut self, field: usize, axis: usize) {
        self.blur();
        let (Some(index), others) = self.detail_selection() else {
            return;
        };
        let Some(partition) = &self.world.partition else {
            return;
        };
        if field == 3
            && others.is_empty()
            && let Some(value) = transaction::UTransBuffer::light_scalar(&self.world, index, axis)
        {
            self.numeric.enter(f64::from(value));
            self.numeric_target = Some((vec![index], field, axis));
            return;
        }
        if field >= 3 || axis >= 3 {
            return;
        }
        let targets: Vec<_> = others.iter().copied().chain([index]).collect();
        let value = Self::component(&partition.transforms[index], field, axis);
        if others
            .iter()
            .any(|&i| Self::component(&partition.transforms[i], field, axis) != value)
        {
            self.numeric.enter_mixed(field == 1);
        } else {
            self.numeric.enter(value);
        }
        self.numeric_target = Some((targets, field, axis));
    }

    /// Preserve untouched axes and compute scale ratios per selected actor.
    fn apply_number(
        &mut self,
        targets: &[usize],
        field: usize,
        axis: usize,
        value: f64,
    ) -> Result<(), String> {
        if field == 3
            && let [index] = targets
        {
            self.transactions
                .edit_light(&mut self.world, *index, axis, value as f32, false)
                .map_err(|e| format!("Commit light property {axis}: {e}"))?;
            self.end_axis();
            return Ok(());
        }
        let partition = self
            .world
            .partition
            .as_ref()
            .ok_or("Missing transform partition")?;
        let mut updates = std::collections::BTreeMap::new();
        for &index in targets {
            let mut pose = *partition
                .transforms
                .get(index)
                .ok_or_else(|| format!("Missing transform {index}"))?;
            let original = Self::component(&pose, field, axis);
            if value == original {
                continue;
            }
            match field {
                0 => pose.translation[axis] = value,
                1 => {
                    let mut rotation = pose.rotation.rotator();
                    rotation[[2, 0, 1][axis]] = value;
                    pose.rotation = ue_core::transform::FQuat::from_rotator(rotation);
                }
                _ => {
                    if self.preserve_scale_ratio && original != 0. {
                        pose.scale = pose.scale.map(|s| s * (value / original));
                    }
                    pose.scale[axis] = value;
                }
            }
            updates.insert(index, pose);
        }
        if !updates.is_empty() {
            self.transactions
                .transform(&mut self.world, updates)
                .map_err(|e| format!("Set transform axis {axis}: {e}"))?;
            self.end_axis();
        }
        Ok(())
    }

    /// Apply a typed value to the original selection in one transaction.
    fn commit_number(&mut self, stay: bool) {
        let Some((targets, field, axis)) = self.numeric_target.take() else {
            return;
        };
        self.numeric.input.commit();
        let (active, others) = self.detail_selection();
        if !others
            .iter()
            .copied()
            .chain(active)
            .eq(targets.iter().copied())
        {
            return;
        }
        if let Some(value) = self.numeric.number()
            && let Err(e) = self.apply_number(&targets, field, axis, value)
        {
            self.error = Some(format!("Commit numeric property: {e}"));
        }
        if stay {
            self.edit_number(field, axis);
        }
    }

    /// Adjust a single world transform coordinate from a Details panel drag.
    pub fn scrub(&mut self, field: usize, axis: usize, dx: i32) {
        let (Some(i), []) = self.detail_selection() else {
            return;
        };
        let Some(p) = &self.world.partition else {
            return;
        };
        if field == 3 {
            let (_, distance) = self.spin.get_or_insert((p.transforms[i], 0.));
            *distance += f64::from(dx);
            if let Err(e) =
                self.transactions
                    .edit_light(&mut self.world, i, axis, *distance as f32, true)
            {
                self.error = Some(format!("Drag light property {axis}: {e}"));
            }
            return;
        }
        if axis >= 3 || dx == 0 {
            return;
        }
        let (start, distance) = self.spin.get_or_insert((p.transforms[i], 0.));
        *distance += f64::from(dx);
        let mut next = *start;
        let delta = *distance;
        match field {
            0 => next.translation[axis] += delta,
            1 => {
                let mut rotation = next.rotation.rotator();
                rotation[[2, 0, 1][axis]] += delta;
                next.rotation = ue_core::transform::FQuat::from_rotator(rotation);
            }
            2 => {
                next.scale[axis] += delta / 100.;
                if self.preserve_scale_ratio && start.scale[axis] != 0. {
                    let ratio = next.scale[axis] / start.scale[axis];
                    next.scale = start.scale.map(|s| s * ratio);
                }
                if next.scale[axis].abs() < 1e-5 {
                    return;
                }
            }
            _ => return,
        }
        if delta == 0. {
            next = *start;
        }
        if let Err(e) = self
            .transactions
            .transform(&mut self.world, [(i, next)].into())
        {
            self.error = Some(format!("Details drag failed: {e}"));
        }
    }

    /// Share the asset grid and folder tree between the permanent tab and the floating drawer.
    fn paint_browser(&self, ui: &mut Canvas, r: Rect, state: &FContentBrowserState, drawer: bool) {
        let browser = content_browser::SContentBrowser {
            bounds: r,
            view: state.view,
        };
        if state.shapes {
            browser.paint(ui, Action::Spawn, Action::Menu(6));
        }
        if let Some(project) = &self.project {
            let data = content_browser::FAssetView {
                paths: &state.paths,
                config: &state.config,
                project,
                search: &state.search,
                filtered: &state.filtered,
                assets: self.assets(),
                selected: state
                    .folder
                    .map(content_browser::FAssetViewItem::Folder)
                    .or_else(|| {
                        state
                            .synced_asset
                            .or(self.asset)
                            .map(content_browser::FAssetViewItem::Asset)
                    }),
                offset: state.offset,
                synced: state.synced_asset,
                playing: self.sound.playing(),
                shapes: state.shapes,
            };
            browser.project(
                ui,
                data,
                content_browser::BrowserCommands {
                    browser: Action::Browser,
                    select: Action::Asset,
                    preview_sound: Action::PreviewSound,
                    folder: Action::FolderTile,
                    scroll: Action::ScrollBar(Panel::Content),
                    shapes: Action::Shapes,
                    search: [Action::Search, Action::ClearSearch],
                    navigate: Action::Path,
                    dock: drawer.then_some(Action::DockInLayout),
                },
            );
        }
    }

    /// Arrange docks, viewport and overlays from the current physical size.
    pub fn paint(&self, width: i32, height: i32, pointer: Point) -> Canvas {
        self.paint_scaled(
            width,
            height,
            pointer,
            slate_core::FSlateLayoutTransform::IDENTITY,
        )
    }

    /// Use the same monitor transform for text layout, hit testing and painting.
    pub fn paint_scaled(
        &self,
        width: i32,
        height: i32,
        pointer: Point,
        transform: slate_core::FSlateLayoutTransform,
    ) -> Canvas {
        let mut ui = Canvas::new(width, height, pointer);
        ui.transform = transform;
        ui.draw.fill(ui.draw.bounds, BACKGROUND);
        if self.immersive() {
            let (tools, scene) = self.active_pane(width, height);
            self.camera.paint(&mut ui, scene, self, self.selected);
            self.paint_unit_stats(&mut ui, scene);
            ui.draw.set_clip(tools);
            self.project_bar(&mut ui, tools, &self.camera, 0.);
            ui.draw.set_clip(ui.draw.bounds);
            self.paint_menus(&mut ui);
            return ui;
        }
        if self.preview {
            self.camera
                .paint(&mut ui, Rect::new(0, 0, width, height), self, None);
            self.paint_unit_stats(&mut ui, Rect::new(0, 0, width, height));
            ui.draw.fill(Rect::new(12, 12, 172, 42), 0x242424);
            ui.button(
                Rect::new(12, 12, 172, 42),
                "Exit Preview   Esc",
                Action::Preview,
                false,
            );
            return ui;
        }
        if self.project.is_some() && !self.layout.maximized {
            slate_core::SWindow::paint_frame(&mut ui.draw);
        }
        let g = self.layout.geometry(width, height);
        if self.project.is_some() {
            ui.transform = transform.after_auto_height(
                g.major,
                slate::SDockingTabStack::<Panel>::MAJOR_DESIRED_HEIGHT,
                g.frame_bottom,
            );
        }
        if self.home.active {
            self.toolbar(&mut ui, &g);
            let mut body = if self.project.is_some() {
                slate_core::SWindow::client_area(ui.draw.bounds, self.layout.maximized)
            } else {
                ui.draw.bounds
            };
            body.min.y = g.major.max.y;
            self.home
                .paint(&mut ui, body, Action::OpenRecent, Action::Home);
            if self.menu.is_none()
                && let Some(tip) = ui.icon_tip()
            {
                ui.paint_icon_caption(tip);
            }
            if let Some(n) = self.menu {
                self.popup(&mut ui, n);
            }
            return ui;
        }
        self.paint_panes(&mut ui, &g);
        self.toolbar(&mut ui, &g);
        for (i, &well) in g.wells.iter().enumerate() {
            let r = self.layout.tabs.stacks[i].content(well);
            match self.layout.tabs.active(i) {
                Some(Panel::Outliner) => {
                    let mut outliner = self.outliner();
                    outliner.height_remainder = g.well_height_remainders[i];
                    outliner.width_remainder = g.well_width_remainders[i];
                    outliner.paint(
                        &mut ui,
                        r,
                        [Action::Select, |i| Action::BranchVisibility(Item::Actor(i))],
                        Action::ScrollBar(Panel::Outliner),
                        scene_outliner::FOutlinerActions {
                            create_folder: Action::CreateFolder,
                            select_folder: Action::SelectFolder,
                            rename: self
                                .rename_row
                                .map(|i| (i, &self.name_edit, Action::OutlinerName)),
                            search: Action::OutlinerSearch,
                            clear: Action::ClearOutliner,
                            collapse: Action::Collapse,
                            filter: Action::DrawableOnly,
                            settings: Action::Menu(31),
                            label: Action::SortOutliner(EOutlinerColumn::Label),
                            kind: Action::SortOutliner(EOutlinerColumn::Type),
                            history: Action::OutlinerHistory,
                            resize: Action::ResizeColumn,
                        },
                        [Action::Branch, Action::BranchVisibility],
                    );
                }
                Some(Panel::Details) if self.skeleton.is_some() => {
                    if let Some(editor) = &self.skeleton {
                        editor.paint(
                            &mut ui,
                            r,
                            self.detail_offset,
                            Action::Persona,
                            Action::ScrollBar(Panel::Details),
                        );
                    }
                }
                Some(Panel::Details) if self.texture.is_some() => {
                    if let Some(editor) = &self.texture {
                        editor.paint(&mut ui, r, Action::Texture);
                    }
                }
                Some(Panel::Details) if self.material.is_some() => {
                    if let Some(editor) = &self.material {
                        editor.paint(
                            &mut ui,
                            r,
                            Action::Material,
                            self.world
                                .geometry
                                .as_ref()
                                .is_some_and(|s| s.mode == EMeshView::Source),
                        );
                    }
                }
                Some(Panel::Details) => {
                    ui.draw.fill(r, slate::PANEL);
                    let r = self.panel_body(Panel::Details, r);
                    self.details(ui.transform).paint(
                        &mut ui,
                        r,
                        Action::Move,
                        (
                            if self.detail_selection().1.is_empty() {
                                Action::Scrub
                            } else {
                                Action::EditNumber
                            },
                            Action::PreserveScaleRatio,
                        ),
                        Action::Toggle,
                    );
                }
                Some(Panel::OutputLog) => {
                    if !self.status_bar.log.open {
                        self.status_bar
                            .log
                            .paint(&mut ui, r, Self::log_commands(), false);
                    }
                }
                Some(Panel::Content) => {
                    let state = if self.status_bar.content_open {
                        self.other_browser.as_ref().unwrap_or(&self.browser)
                    } else {
                        &self.browser
                    };
                    self.paint_browser(&mut ui, r, state, false);
                }
                None => {}
            }
        }
        self.layout.paint(&mut ui, &g);
        self.detail_popup(&mut ui);
        if self.status_bar.content_open
            && let Some(overlay) = self
                .status_bar
                .overlay(ui.draw.bounds, self.layout.maximized)
        {
            overlay.paint(
                &mut ui,
                Action::ResizeDrawer,
                self.status_bar.content_drawer.resizing(),
            );
            let mut content = overlay.content;
            content.clip(status_bar::SStatusBar::content_area(
                ui.draw.bounds,
                self.layout.maximized,
            ));
            ui.hit(content, Action::DrawerSurface);
            self.paint_browser(&mut ui, content, &self.browser, true);
        }
        self.status(&mut ui);
        if let Some(field) = ui
            .anchor(Action::LogConsole)
            .or_else(|| ui.anchor(Action::Console))
        {
            self.status_bar.log.paint_suggestions(
                &mut ui,
                field,
                Action::CompleteCommand,
                Action::Console,
            );
        }
        self.actor_search.paint_history(
            &mut ui,
            Action::OutlinerSearch,
            Action::Dismiss,
            Action::RecallOutliner,
        );
        if let Some(error) = self.rename_error()
            && let Some(anchor) = ui.anchor(Action::OutlinerName)
        {
            slate::SPopupErrorText::paint(&mut ui, anchor, &error);
        }
        self.paint_menus(&mut ui);
        ui
    }

    /// Draw the right-hand unit counters inside the active viewport's clip.
    fn paint_unit_stats(&self, ui: &mut Canvas, scene: Rect) {
        if !self.unit_stats.enabled {
            return;
        }
        let previous = ui.draw.clip;
        let mut clip = scene;
        clip.clip(previous);
        ui.draw.set_clip(clip);
        let font = slate_core::font::FSlateFontInfo::NORMAL;
        let x = scene.max.x - 110;
        let mut top = scene.min.y + scene.height() / 5;
        for (title, value, color) in self.unit_stats.rows() {
            let title = format!("{title}:   ");
            let (width, height, _) = ui.transform.measure(&title, font).unwrap_or_default();
            let line = height * 11 / 10;
            let mut cell = |left, text: &str, tint| {
                ui.label(
                    Rect::new(left + 1, top + 1, scene.max.x, top + line + 1),
                    text,
                    font,
                    0,
                );
                ui.label(
                    Rect::new(left, top, scene.max.x, top + line),
                    text,
                    font,
                    tint,
                );
            };
            cell(x - width, &title, 0xffffff);
            cell(x, &format!("{value:.2} ms"), color);
            top += line;
        }
        ui.draw.set_clip(previous);
    }

    /// Place popup layers above either the normal or immersive active viewport.
    fn paint_menus(&self, ui: &mut Canvas) {
        if let Some(n) = self.menu {
            ui.set_menu_focus(self.menu_focus);
            self.popup(ui, n);
            if let Some(child) = self.submenu {
                self.paint_submenus(ui, child);
            }
        } else if self.show_tooltips
            && let Some(tip) = ui.icon_tip()
            && !ui.paint_icon_caption(tip)
        {
            self.paint_icon_tip(ui, tip);
        }
    }
}

impl SLevelEditor {
    /// Drain timestamped tracing events on the UI thread.
    pub fn append_log(&mut self, message: &str) {
        self.status_bar.log.append(message);
    }

    /// Limit the actor picker to the available vertical space.
    fn actor_menu(&self, height: i32) -> (usize, usize) {
        let top = if self.session.is_some() { 94 } else { 25 };
        let count = ((height - top - 16) / 27).max(1) as usize;
        let length = self.world.actors.len().min(count);
        (
            self.actor_menu_start.min(self.world.actors.len() - length),
            length,
        )
    }

    /// Share command bindings between the dock tab and temporary drawer.
    fn log_commands() -> status_bar::FLogCommands<Action> {
        status_bar::FLogCommands {
            command: Action::Log,
            clear: Action::ClearLog,
            console: Action::LogConsole,
            clear_input: Action::ClearCommand,
        }
    }

    /// Resolve scrollbar geometry from the active log presentation.
    pub fn drag_log(
        &mut self,
        canvas: &Canvas,
        p: Point,
        horizontal: bool,
        grab: Option<i32>,
    ) -> Option<i32> {
        let bounds = canvas.draw.bounds;
        let r = if self.status_bar.log.open {
            self.status_bar
                .overlay(bounds, self.layout.maximized)?
                .content
        } else {
            self.panel_content(bounds.width(), bounds.height(), Panel::OutputLog)?
        };
        let (bar, line) = self.status_bar.log.track(r, canvas.transform, horizontal);
        if bar.range == 0 {
            return None;
        }
        let anchor = grab.unwrap_or_else(|| {
            if horizontal {
                bar.grab_x(p)
            } else {
                bar.grab(p)
            }
        });
        if grab.is_some() || !bar.thumb.contains(p) {
            self.status_bar.log.drag(bar, line, p, horizontal, anchor);
        }
        Some(anchor)
    }

    /// Consume wheel input over the active popup or output drawer before viewport navigation.
    pub fn scroll_log(&mut self, bounds: Rect, p: Point, rows: i32) -> bool {
        if self.searchable_menu() {
            let cap = if matches!(
                self.menu,
                Some(Self::LEVEL_PICKER | Self::ASSET_PICKER | Self::MATERIAL_PICKER)
            ) {
                self.assets().len()
            } else {
                32
            };
            self.menu_start = self
                .menu_start
                .saturating_add_signed(rows as isize)
                .min(cap.saturating_sub(1));
            self.menu_focus = None;
            self.submenu = None;
            return true;
        }
        if self.menu == Some(5) {
            let (start, len) = self.actor_menu(bounds.height());
            self.actor_menu_start = start
                .saturating_add_signed(rows as isize)
                .min(self.world.actors.len() - len);
            return true;
        }
        if self.menu.is_some() {
            return true;
        }
        if !self.status_bar.log.open
            && !self.status_bar.content_open
            && self
                .panel_content(bounds.width(), bounds.height(), Panel::OutputLog)
                .is_some_and(|r| r.contains(p))
        {
            self.status_bar.log.scroll(rows);
            return true;
        }
        let Some(overlay) = self.status_bar.overlay(bounds, self.layout.maximized) else {
            return false;
        };
        if !overlay.content.contains(p)
            || p.y
                >= status_bar::SStatusBar::content_area(bounds, self.layout.maximized)
                    .max
                    .y
        {
            return false;
        }
        if self.status_bar.content_open {
            self.scroll_content(overlay.content, p, rows.signum());
        } else {
            self.status_bar.log.scroll(rows);
        }
        true
    }

    /// Apply the viewport EV100 override with the default lens attenuation.
    fn view_settings(&self, camera: &Camera, origin: [f32; 3]) -> ue_engine::FPostProcessSettings {
        let mut settings = self
            .world
            .post_process_settings(origin, self.post_process.clone());
        if !camera.flags.vignette {
            settings.vignette_intensity = 0.;
        }
        if camera.fixed_exposure {
            settings.auto_exposure_bias = -camera.ev100;
        }
        settings
    }

    /// Execute the supported editor console commands through normal UI actions.
    fn command(&mut self, command: &str) {
        let mut parts = command.trim().splitn(2, char::is_whitespace);
        if parts
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("DumpGPU"))
        {
            let path = parts
                .next()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(|p| std::path::PathBuf::from(p.trim_start_matches("path=").trim_matches('"')))
                .unwrap_or_else(|| {
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis();
                    std::path::PathBuf::from("Saved/GPUDumps")
                        .join(format!("UnrealEditor-WindowsEditor-{stamp}"))
                });
            tracing::info!(target:"Cmd",directory=%path.display(),"DumpGPU");
            self.dump_gpu = Some(path);
            return;
        }
        let normalized = command.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some((_, channel)) = Self::BUFFERS
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(&normalized))
        {
            self.camera.buffer = *channel;
            tracing::info!(target:"Cmd","{command}");
            return;
        }
        let Some((_, action)) = Self::commands(self.selected.is_some())
            .find(|(s, _)| s.eq_ignore_ascii_case(&normalized))
        else {
            if normalized
                .to_ascii_lowercase()
                .starts_with("r.buffervisualizationtarget ")
            {
                tracing::warn!(target:"Cmd","Unavailable buffer: {command}");
            } else {
                self.status_bar.log.open = true;
                tracing::warn!(target:"Cmd","Unknown or unavailable command: {command}");
            }
            return;
        };
        self.execute(action);
        tracing::info!(target:"Cmd","{command}");
    }
}
