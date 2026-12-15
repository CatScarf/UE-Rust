use super::{Action, Canvas, SLevelEditor};
use slate::{ACCENT, EOrientation, FTabManager, SDockTab, SSplitter};
use slate_core::FText;
use slate_core::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Content,
    OutputLog,
    Outliner,
    Details,
}

impl SDockTab for Panel {
    /// Bind tab identifiers to their editor captions.
    fn label(self) -> (slate::Icon, &'static str) {
        match self {
            Self::OutputLog => (
                slate::Icon::OutputLog,
                FText::by_key("StatusBar", "StatusBar_OutputLogButton", "Output Log"),
            ),
            Self::Content => (
                slate::Icon::ContentBrowser,
                FText::localized("ContentBrowser", "ContentBrowserTabName", "Content Browser"),
            ),
            Self::Outliner => (
                slate::Icon::Outliner,
                FText::localized("LevelEditor", "SceneOutlinerTabTitle", "Outliner"),
            ),
            Self::Details => (
                slate::Icon::Details,
                FText::localized("LevelEditor", "DetailsTabTitle", "Details"),
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EViewportConfig {
    OnePane,
    TwoPanesHoriz,
    TwoPanesVert,
    ThreePanesLeft,
    ThreePanesRight,
    ThreePanesTop,
    ThreePanesBottom,
    FourPanesLeft,
    FourPanesRight,
    FourPanesTop,
    FourPanesBottom,
    #[default]
    FourPanes2x2,
}

impl EViewportConfig {
    /// Keep the perspective camera in the same slot across layout changes.
    pub(super) fn slots(self) -> &'static [usize] {
        match self {
            Self::OnePane => &[2],
            Self::TwoPanesHoriz | Self::TwoPanesVert => &[0, 2],
            Self::ThreePanesLeft
            | Self::ThreePanesRight
            | Self::ThreePanesTop
            | Self::ThreePanesBottom => &[0, 1, 2],
            Self::FourPanesLeft
            | Self::FourPanesRight
            | Self::FourPanesTop
            | Self::FourPanesBottom
            | Self::FourPanes2x2 => &[0, 1, 2, 3],
        }
    }

    /// Resolve the native layout type used by the viewport tab.
    fn key(self) -> &'static str {
        match self {
            Self::OnePane => "OnePane",
            Self::TwoPanesHoriz => "TwoPanesHoriz",
            Self::TwoPanesVert => "TwoPanesVert",
            Self::ThreePanesLeft => "ThreePanesLeft",
            Self::ThreePanesRight => "ThreePanesRight",
            Self::ThreePanesTop => "ThreePanesTop",
            Self::ThreePanesBottom => "ThreePanesBottom",
            Self::FourPanesLeft => "FourPanesLeft",
            Self::FourPanesRight => "FourPanesRight",
            Self::FourPanesTop => "FourPanesTop",
            Self::FourPanesBottom => "FourPanesBottom",
            Self::FourPanes2x2 => "FourPanes2x2",
        }
    }

    /// Select the axis of the single divider in a two-pane viewport.
    fn axis(self) -> Option<usize> {
        match self {
            Self::TwoPanesHoriz => Some(0),
            Self::TwoPanesVert => Some(1),
            _ => None,
        }
    }

    /// Return the primary split axis and the side occupied by the perspective viewport.
    fn nested_split(self) -> Option<(usize, bool)> {
        match self {
            Self::ThreePanesLeft | Self::FourPanesLeft => Some((0, true)),
            Self::ThreePanesRight | Self::FourPanesRight => Some((0, false)),
            Self::ThreePanesTop | Self::FourPanesTop => Some((1, true)),
            Self::ThreePanesBottom | Self::FourPanesBottom => Some((1, false)),
            _ => None,
        }
    }

    /// Address the per-instance configuration by its native viewport index.
    fn name(self, index: usize) -> String {
        let id = match self {
            Self::OnePane => 0,
            Self::TwoPanesHoriz | Self::TwoPanesVert => usize::from(index == 2),
            Self::ThreePanesLeft
            | Self::ThreePanesRight
            | Self::ThreePanesTop
            | Self::ThreePanesBottom => [1, 2, 0][index],
            Self::FourPanesLeft
            | Self::FourPanesRight
            | Self::FourPanesTop
            | Self::FourPanesBottom => [1, 2, 0, 3][index],
            Self::FourPanes2x2 => [3, 0, 1, 2][index],
        };
        format!("{}.Viewport 1.Viewport{id}", self.key())
    }
}

struct FPaneGeometry {
    panes: [Rect; 4],
    handles: [Rect; 3],
}

pub(super) struct FAssetEditorViewportLayout {
    pub config: EViewportConfig,
    pub split: bool,
    pub cameras: [super::Camera; 4],
    pub active: usize,
    pub changed: [bool; 4],
    instances: [Option<String>; 4],
    supported: bool,
    dirty: bool,
    ratio: [f32; 3],
}

impl Default for FAssetEditorViewportLayout {
    /// Start with the perspective pane maximized.
    fn default() -> Self {
        use super::ELevelViewportType as View;
        Self {
            config: EViewportConfig::default(),
            split: false,
            cameras: [View::Top, View::Front, View::Perspective, View::Right].map(|projection| {
                super::Camera {
                    projection,
                    mode: ue_engine::EViewModeIndex::Unlit,
                    realtime: false,
                    ..Default::default()
                }
            }),
            active: 2,
            changed: [false; 4],
            instances: Default::default(),
            supported: true,
            dirty: false,
            ratio: [0.5; 3],
        }
    }
}

impl Geometry {
    /// Include the viewport toolbar when dividing the client area.
    fn client(&self) -> Rect {
        let mut area = self.viewport;
        if self.viewport_tools.height() > 0 {
            area.min.y = self.viewport_tools.min.y;
        }
        area
    }
}

impl SLevelEditor {
    /// Preserve each camera while switching between one pane and four.
    pub(super) fn toggle_maximize(&mut self) {
        if self.project.is_none() {
            return;
        }
        if self.preview {
            self.preview = false;
            return;
        }
        if self.panes.config == EViewportConfig::OnePane {
            return;
        }
        self.panes.dirty = true;
        self.panes.split = !self.panes.split;
        if self.panes.split {
            for camera in &mut self.panes.cameras {
                camera.widget = self.camera.widget;
                if camera.projection != super::ELevelViewportType::Perspective
                    && camera.frame.is_none()
                {
                    camera.frame = self.world.frame(None);
                }
            }
        }
    }

    /// Resolve the active client and its sibling camera slots.
    fn pane_camera(&self, index: usize) -> &super::Camera {
        if index == self.panes.active {
            &self.camera
        } else {
            &self.panes.cameras[index]
        }
    }

    /// Divide each pane into a toolbar and an independently clipped scene.
    fn pane_rect(&self, g: &Geometry, index: usize) -> (Rect, Rect) {
        if self.play_state.active() && !self.simulating && index == self.panes.active {
            let area = if self.panes.split {
                self.panes.arrange(g.client()).panes[index]
            } else {
                g.client()
            };
            return (
                Rect::new(area.min.x, area.min.y, area.max.x, area.min.y),
                area,
            );
        }
        if !self.panes.split {
            return (g.viewport_tools, g.viewport);
        }
        let pane = self.panes.arrange(g.client()).panes[index];
        let mut tools = pane;
        tools.max.y = (pane.min.y + g.viewport_tools.height()).min(pane.max.y);
        let mut scene = pane;
        scene.min.y = tools.max.y;
        (tools, scene)
    }

    /// Keep active picking and drag math in the same coordinates as Slate.
    pub(super) fn active_pane(&self, width: i32, height: i32) -> (Rect, Rect) {
        if self.immersive() {
            return Geometry::viewport_rows(Rect::new(0, 0, width, height));
        }
        self.pane_rect(&self.layout.geometry(width, height), self.panes.active)
    }

    /// Direct pointer input to the camera under the cursor before dispatch.
    pub fn focus_viewport(&mut self, bounds: Rect, p: Point) {
        if !self.panes.split || self.preview || self.menu.is_some() {
            return;
        }
        let g = self.layout.geometry(bounds.width(), bounds.height());
        let split = self.panes.arrange(g.client());
        if let Some(i) = split.panes.iter().position(|r| r.contains(p))
            && i != self.panes.active
        {
            self.activate_pane(i);
        }
    }

    /// Swap the current camera with the selected pane's stored client.
    fn activate_pane(&mut self, i: usize) {
        if i != self.panes.active {
            let old = self.panes.active;
            self.panes.cameras[i].widget = self.camera.widget;
            std::mem::swap(&mut self.camera, &mut self.panes.cameras[old]);
            std::mem::swap(&mut self.camera, &mut self.panes.cameras[i]);
            self.panes.active = i;
        }
    }

    /// Paint inactive panes first so command anchors resolve to the focused pane.
    pub(super) fn paint_panes(&self, ui: &mut Canvas, g: &Geometry) {
        if !self.layout.viewport_open {
            return;
        }
        let active = self.panes.active;
        if self.panes.split {
            let split = self.panes.arrange(g.client());
            for (i, r) in split.handles.into_iter().enumerate() {
                if r.width() <= 0 || r.height() <= 0 {
                    continue;
                }
                ui.draw.fill(r, slate::BACKGROUND);
                ui.hit(r, Action::Resize(3 + i));
            }
        }
        for i in self
            .panes
            .config
            .slots()
            .iter()
            .copied()
            .filter(|&i| self.panes.split && i != active)
            .chain([active])
        {
            let (tools, scene) = self.pane_rect(g, i);
            let camera = self.pane_camera(i);
            if scene.width() > 0 && scene.height() > 0 {
                if i == active && self.play_state.active() && !self.simulating {
                    ui.draw.set_clip(scene);
                    ui.draw.viewport(scene);
                } else {
                    camera.paint(ui, scene, self, self.selected);
                }
                if i == active {
                    self.paint_unit_stats(ui, scene);
                }
                if i == active && tools.height() > 0 {
                    let mut indicator = scene;
                    indicator.max.y = indicator.min.y + 1;
                    let color = slate::ACCENT;
                    slate::SComplexGradient {
                        colors: &[color, color | 0xff000000, color],
                        orientation: EOrientation::Vertical,
                    }
                    .paint(&mut ui.draw, indicator);
                }
            }
            if tools.height() > 0 {
                ui.draw.set_clip(tools);
                self.project_bar(
                    ui,
                    tools,
                    camera,
                    if tools.width() == g.viewport_tools.width() {
                        g.viewport_width_remainder
                    } else {
                        0.
                    },
                );
            }
            ui.draw.set_clip(ui.draw.bounds);
        }
    }

    /// Keep the perspective view first for screen probes and resolution scaling.
    pub fn views(&self, width: i32, height: i32) -> Vec<ue_engine::FSceneView> {
        if self.home.active || (!self.layout.viewport_open && !self.preview) {
            return Vec::new();
        }
        let mut views = vec![self.view(width, height)];
        if self.panes.split && !self.preview {
            let g = self.layout.geometry(width, height);
            for &i in self.panes.config.slots() {
                let (_, r) = self.pane_rect(&g, i);
                if i == self.panes.active || r.width() <= 0 || r.height() <= 0 {
                    continue;
                }
                let camera = self.pane_camera(i);
                let mut view = camera.view(r, self.selected);
                if !camera.game_view {
                    view.additional_selected
                        .extend(self.selection.earlier.iter().copied());
                }
                view.grid_interval = self.grids.interval();
                view.grid_power_of_two = self.grids.power_of_two;
                view.post_process = self.view_settings(camera, view.origin);
                views.push(view);
            }
            views.sort_by_key(|v| v.parallel);
        }
        views
    }
}

#[derive(Clone, Copy)]
enum Gesture {
    Column([i32; 2], i32, f32),
    PaneDivider(usize, Point, [f32; 3]),
    Tab(Panel, Point),
    Divider(usize, i32, [Option<f32>; 3]),
}

impl Geometry {
    /// Arrange a viewport toolbar and client in either a dock or an immersive overlay.
    fn viewport_rows(main: Rect) -> (Rect, Rect) {
        use slate_core::layout::{SVerticalBox, Slot};
        let height = slate::FToolBarStyle::VIEWPORT
            .row_height()
            .min(main.height());
        let rows = SVerticalBox::on_arrange_children(main, &[Slot::auto(0, height), Slot::fill(1)]);
        (rows[0], rows[1])
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FViewportTab;

impl SDockTab for FViewportTab {
    /// Resolve the primary viewport tab caption from the level editor resources.
    fn label(self) -> (slate::Icon, &'static str) {
        (
            slate::Icon::Viewports,
            FText::localized("LevelViewportTypes", "LevelEditorViewport", "Viewport 1"),
        )
    }
}

pub(super) struct LevelLayout {
    pub viewport_open: bool,
    pub hide_viewport_tabs: bool,
    pub tabs: FTabManager<Panel, 3>,
    ratios: [Option<f32>; 3],
    project: bool,
    pub maximized: bool,
    gesture: Option<Gesture>,
}

impl Default for LevelLayout {
    /// Start with a bottom browser and two separate inspector wells.
    fn default() -> Self {
        Self {
            viewport_open: true,
            hide_viewport_tabs: true,
            tabs: {
                let mut tabs = FTabManager::new([Panel::Content, Panel::Outliner, Panel::Details]);
                tabs.register(Panel::OutputLog, 0);
                tabs
            },
            ratios: [None; 3],
            project: false,
            maximized: false,
            gesture: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Geometry {
    pub title: Rect,
    pub major: Rect,
    pub frame_bottom: i32,
    pub tools: Rect,
    pub viewport_tools: Rect,
    viewport_tab: Rect,
    pub viewport: Rect,
    pub wells: [Rect; 3],
    pub viewport_width_remainder: f32,
    pub well_height_remainders: [f32; 3],
    pub well_width_remainders: [f32; 3],
    handles: [Option<SSplitter>; 3],
}

impl FAssetEditorViewportLayout {
    const SECTION: &'static str = "SlateAdditionalLayoutConfig";
    const SETTINGS: &'static str = "/Script/UnrealEd.LevelEditorViewportSettings";
    const INSTANCES: &'static str = "PerInstanceSettings";

    /// Determine whether three orthographic clients share a secondary splitter.
    fn stacked_three(&self) -> bool {
        self.config.nested_split().is_some() && self.config.slots().len() == 4
    }

    /// Arrange the visible clients and expose handles by drag axis.
    fn arrange(&self, area: Rect) -> FPaneGeometry {
        let divide = |r: Rect, axis: usize| {
            let orientation = [EOrientation::Horizontal, EOrientation::Vertical][axis];
            let span = SSplitter::child_space([r.width(), r.height()][axis]);
            SSplitter::arrange(
                r,
                orientation,
                (span as f32 * self.ratio[axis]).round() as i32,
                [20; 2],
            )
        };
        let mut handles = [Rect::default(); 3];
        let mut panes = [Rect::default(); 4];
        if let Some((axis, first)) = self.config.nested_split() {
            let primary = divide(area, axis);
            handles[axis] = primary.handle;
            let (large, stack) = if first {
                (primary.first, primary.second)
            } else {
                (primary.second, primary.first)
            };
            panes[2] = large;
            if self.stacked_three() {
                let orientation = [EOrientation::Horizontal, EOrientation::Vertical][1 - axis];
                let (cells, dividers) = SSplitter::arrange_three(
                    stack,
                    orientation,
                    [self.ratio[1 - axis], self.ratio[2]],
                );
                [panes[0], panes[1], panes[3]] = cells;
                [handles[1 - axis], handles[2]] = dividers;
            } else {
                let secondary = divide(stack, 1 - axis);
                handles[1 - axis] = secondary.handle;
                panes[0] = secondary.first;
                panes[1] = secondary.second;
            }
        } else if let Some(axis) = self.config.axis() {
            let split = divide(area, axis);
            handles[axis] = split.handle;
            panes[0] = split.first;
            panes[2] = split.second;
        } else {
            let quad = slate::SSplitter2x2::arrange(area, [self.ratio[0], self.ratio[1]]);
            handles[..2].copy_from_slice(&quad.handles);
            panes = quad.panes;
        }
        FPaneGeometry { panes, handles }
    }

    /// Match only a named viewport in the current level editor tab.
    fn instance<'a>(entries: &[&'a str], name: &str) -> Option<&'a str> {
        entries.iter().copied().find(|entry| {
            entry
                .trim_start_matches('(')
                .split(',')
                .next()
                .and_then(|part| part.trim().strip_prefix("ConfigName="))
                .is_some_and(|id| id.trim_matches('"') == name)
        })
    }

    /// Read a projection from the native config struct.
    fn projection(entry: &str) -> Option<super::ELevelViewportType> {
        use super::ELevelViewportType as View;
        let value = entry
            .split_once("ViewportType=")?
            .1
            .split([',', ')'])
            .next()?
            .trim();
        match value {
            "LVT_OrthoXY" | "LVT_OrthoTop" | "0" => Some(View::Top),
            "LVT_OrthoXZ" | "LVT_OrthoLeft" | "1" => Some(View::Left),
            "LVT_OrthoYZ" | "LVT_OrthoBack" | "2" => Some(View::Back),
            "LVT_Perspective" | "3" => Some(View::Perspective),
            "LVT_OrthoNegativeXY" | "LVT_OrthoBottom" | "5" => Some(View::Bottom),
            "LVT_OrthoNegativeXZ" | "LVT_OrthoRight" | "6" => Some(View::Right),
            "LVT_OrthoNegativeYZ" | "LVT_OrthoFront" | "7" => Some(View::Front),
            _ => None,
        }
    }

    /// Merge a changed projection into an existing per-instance structure.
    fn write_projection(
        &self,
        file: &mut FConfigFile,
        index: usize,
        projection: super::ELevelViewportType,
    ) -> Result<(), String> {
        use super::ELevelViewportType as View;
        let value = match projection {
            View::Top => "LVT_OrthoXY",
            View::Bottom => "LVT_OrthoNegativeXY",
            View::Front => "LVT_OrthoNegativeYZ",
            View::Back => "LVT_OrthoYZ",
            View::Left => "LVT_OrthoXZ",
            View::Right => "LVT_OrthoNegativeXZ",
            View::Perspective => "LVT_Perspective",
        };
        let name = self.config.name(index);
        let current = Self::instance(&file.repeated(Self::SETTINGS, Self::INSTANCES), &name)
            .map(str::to_owned);
        let source = current.as_ref().or(self.instances[index].as_ref());
        let updated = if let Some(source) = source {
            if let Some((prefix, tail)) = source.split_once("ViewportType=") {
                let stop = tail
                    .find([',', ')'])
                    .ok_or_else(|| format!("Unterminated projection for {name}"))?;
                format!("{prefix}ViewportType={value}{}", &tail[stop..])
            } else {
                let (prefix, fields) = source
                    .split_once("ConfigSettings=(")
                    .ok_or_else(|| format!("Invalid viewport settings for {name}"))?;
                let separator = if fields.starts_with(')') { "" } else { "," };
                format!("{prefix}ConfigSettings=(ViewportType={value}{separator}{fields}")
            }
        } else {
            format!("(ConfigName=\"{name}\",ConfigSettings=(ViewportType={value}))")
        };
        file.update_array_entry(
            Self::SETTINGS,
            Self::INSTANCES,
            current.as_deref(),
            &updated,
        )
        .map_err(|e| format!("Update {name}: {e}"))
    }
}

impl SLevelEditor {
    /// Replace the viewport arrangement while preserving the current perspective camera.
    pub(super) fn set_viewport_config(&mut self, config: EViewportConfig) -> Result<(), String> {
        if self.project.is_none() || self.panes.config == config {
            return Ok(());
        }
        self.save_panes()
            .map_err(|e| format!("Save previous layout: {e}"))?;
        let mut layers = Vec::new();
        if let Some(path) = &self.settings
            && let Some(file) =
                FConfigFile::optional(path).map_err(|e| format!("Read pane preferences: {e}"))?
        {
            layers.push(file);
        }
        self.preview = false;
        self.activate_pane(2);
        self.panes = Default::default();
        self.load_panes(&layers, Some(config));
        self.panes.dirty = true;
        Ok(())
    }

    /// Restore the native splitter, maximize target and per-pane projection settings.
    pub(super) fn restore_panes(&mut self, layers: &[FConfigFile]) {
        self.load_panes(layers, None);
    }

    /// Apply stored camera settings and avoid maximizing a newly selected layout.
    fn load_panes(&mut self, layers: &[FConfigFile], replacement: Option<EViewportConfig>) {
        use FAssetEditorViewportLayout as Layout;
        let setting = |key: &str| {
            layers
                .iter()
                .rev()
                .find_map(|f| f.values(Layout::SECTION, key).last().copied())
        };
        let config = replacement.or_else(|| match setting("Viewport 1.LayoutType") {
            Some("OnePane") => Some(EViewportConfig::OnePane),
            Some("TwoPanesHoriz") => Some(EViewportConfig::TwoPanesHoriz),
            Some("TwoPanesVert") => Some(EViewportConfig::TwoPanesVert),
            Some("ThreePanesLeft") => Some(EViewportConfig::ThreePanesLeft),
            Some("ThreePanesRight") => Some(EViewportConfig::ThreePanesRight),
            Some("ThreePanesTop") => Some(EViewportConfig::ThreePanesTop),
            Some("ThreePanesBottom") => Some(EViewportConfig::ThreePanesBottom),
            Some("FourPanesLeft") => Some(EViewportConfig::FourPanesLeft),
            Some("FourPanesRight") => Some(EViewportConfig::FourPanesRight),
            Some("FourPanesTop") => Some(EViewportConfig::FourPanesTop),
            Some("FourPanesBottom") => Some(EViewportConfig::FourPanesBottom),
            Some("FourPanes2x2") | None => Some(EViewportConfig::FourPanes2x2),
            _ => None,
        });
        let Some(config) = config else {
            self.panes.supported = false;
            return;
        };
        self.panes.config = config;
        let key = |suffix: &str| format!("{}.Viewport 1.{suffix}", config.key());
        let share = |suffix: &str, default: f32| {
            setting(&key(suffix))
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|n| (0.0..=1.0).contains(n))
                .unwrap_or(default)
        };
        if let Some((axis, _)) = config.nested_split() {
            self.panes.cameras[1].projection = super::ELevelViewportType::Left;
            self.panes.ratio[axis] = share("Percentage0", 0.5);
            if self.panes.stacked_three() {
                self.panes.cameras[3].projection = super::ELevelViewportType::Back;
                let a = share("Percentage1", 0.333);
                let b = share("Percentage2", 0.333);
                // Store cumulative boundaries so dragging one leaves the other fixed.
                (self.panes.ratio[1 - axis], self.panes.ratio[2]) = if a + b <= 1. {
                    (a, a + b)
                } else {
                    (0.333, 0.666)
                };
            } else {
                self.panes.ratio[1 - axis] = share("Percentage1", 0.5);
            }
        } else if let Some(axis) = config.axis() {
            self.panes.ratio[axis] = share("Percentage", 0.5);
        } else if let Some(vector) = setting(&key("Percentages0")) {
            for (axis, prefix) in ["X=", "Y="].into_iter().enumerate() {
                if let Some(n) = vector
                    .split_whitespace()
                    .find_map(|v| v.strip_prefix(prefix))
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|n| (0.0..=1.0).contains(n))
                {
                    self.panes.ratio[axis] = n;
                }
            }
        }
        let mut entries = Vec::new();
        for file in layers {
            file.apply_array(Layout::SETTINGS, Layout::INSTANCES, &mut entries);
        }
        for &i in self.panes.config.slots() {
            let entry = Layout::instance(&entries, &config.name(i));
            self.panes.instances[i] = entry.map(str::to_owned);
            if let Some(projection) = entry.and_then(Layout::projection) {
                let camera = if i == self.panes.active {
                    &mut self.camera
                } else {
                    &mut self.panes.cameras[i]
                };
                camera.projection = projection;
                if projection != super::ELevelViewportType::Perspective {
                    camera.mode = ue_engine::EViewModeIndex::Unlit;
                    camera.frame = self.world.frame(None);
                    camera.pose = None;
                } else {
                    camera.mode = ue_engine::EViewModeIndex::Lit;
                    camera.pose = self.world.perspective_view();
                }
            }
        }
        let maximized = layers
            .iter()
            .rev()
            .find_map(|f| f.get_bool(Layout::SECTION, &key("bIsMaximized")))
            .unwrap_or(true);
        self.toggle_maximize();
        if maximized && replacement.is_none() {
            if let Some(name) = setting(&key("MaximizedViewport"))
                && let Some(i) = config
                    .slots()
                    .iter()
                    .copied()
                    .find(|&i| config.name(i) == name)
            {
                self.activate_pane(i);
            }
            self.panes.split = false;
        }
        self.panes.dirty = false;
    }

    /// Merge completed pane changes into the latest per-project user settings.
    fn save_panes(&mut self) -> Result<(), String> {
        use FAssetEditorViewportLayout as Layout;
        let Some(path) = &self.settings else {
            return Ok(());
        };
        if !self.panes.supported || (!self.panes.dirty && !self.panes.changed.contains(&true)) {
            return Ok(());
        }
        let mut file = FConfigFile::optional(path)
            .map_err(|e| format!("Read viewport layout: {e}"))?
            .unwrap_or_default();
        if self.panes.dirty {
            let config = self.panes.config;
            file.set_string(Layout::SECTION, "Viewport 1.LayoutType", config.key())
                .map_err(|e| format!("Set layout type: {e}"))?;
            let mut set = |suffix: &str, value: &str| {
                file.set_string(
                    Layout::SECTION,
                    &format!("{}.Viewport 1.{suffix}", config.key()),
                    value,
                )
                .map_err(|e| format!("Set viewport {suffix}: {e}"))
            };
            if config != EViewportConfig::OnePane {
                set(
                    "bIsMaximized",
                    if self.panes.split { "False" } else { "True" },
                )
                .map_err(|e| format!("Save maximize flag: {e}"))?;
                let name = config.name(self.panes.active);
                set(
                    "MaximizedViewport",
                    if self.panes.split { "None" } else { &name },
                )
                .map_err(|e| format!("Save maximize target: {e}"))?;
            }
            if let Some(axis) = config.axis() {
                set("Percentage", &format!("{:.6}", self.panes.ratio[axis]))
                    .map_err(|e| format!("Save split ratio: {e}"))?;
            } else if let Some((axis, _)) = config.nested_split() {
                for (key, i) in [("Percentage0", axis), ("Percentage1", 1 - axis)] {
                    set(key, &format!("{:.6}", self.panes.ratio[i]))
                        .map_err(|e| format!("Save {key}: {e}"))?;
                }
                if self.panes.stacked_three() {
                    let middle = self.panes.ratio[2] - self.panes.ratio[1 - axis];
                    set("Percentage2", &format!("{middle:.6}"))
                        .map_err(|e| format!("Save third split: {e}"))?;
                }
            } else if config == EViewportConfig::FourPanes2x2 {
                let [x, y, _] = self.panes.ratio;
                for (i, [w, h]) in [[x, y], [x, 1. - y], [1. - x, y], [1. - x, 1. - y]]
                    .into_iter()
                    .enumerate()
                {
                    set(&format!("Percentages{i}"), &format!("X={w:.3} Y={h:.3}"))
                        .map_err(|e| format!("Save pane {i}: {e}"))?;
                }
            }
        }
        for (i, &changed) in self.panes.changed.iter().enumerate() {
            if changed {
                self.panes
                    .write_projection(&mut file, i, self.pane_camera(i).projection)
                    .map_err(|e| format!("Save projection {i}: {e}"))?;
            }
        }
        file.save_settings(path)
            .map_err(|e| format!("Write viewport layout: {e}"))?;
        self.panes.dirty = false;
        self.panes.changed = [false; 4];
        Ok(())
    }
}

impl Geometry {
    /// Stack title, foreground dock tab and editor toolbars above the flexible content area.
    fn frame(&mut self, w: i32, h: i32, maximized: bool) -> Rect {
        use slate_core::layout::{FMargin, SVerticalBox, Slot};
        let mut bounds = slate_core::SWindow::client_area(Rect::new(0, 0, w, h), maximized);
        bounds.max.y = (status_bar::SStatusBar::bounds(bounds).min.y - 4).max(bounds.min.y);
        let tab = slate::SDockingTabStack::<Panel>::MAJOR_HEIGHT;
        let title = Slot::auto(
            0,
            slate::SDockingTabStack::<Panel>::window_margin_for_chromes().top,
        );
        let mut tools = Slot::auto(0, slate::FToolBarStyle::SLIM.row_height());
        tools.padding.bottom = 2;
        let mut secondary = Slot::auto(0, 0);
        secondary.padding.bottom = 2;
        let mut content = Slot::fill(1);
        content.padding = FMargin {
            top: 2,
            ..FMargin::symmetric(4, 0)
        };
        let rows = SVerticalBox::on_arrange_children(
            bounds,
            &[title, Slot::auto(0, tab), tools, secondary, content],
        );
        self.title = rows[0];
        self.major = rows[1];
        self.frame_bottom = rows[4].max.y;
        self.tools = rows[2];
        rows[4]
    }

    /// Allocate child slots only for occupied wells.
    fn arrange(
        tabs: &FTabManager<Panel, 3>,
        ratios: [Option<f32>; 3],
        project: bool,
        maximized: bool,
        show_tabs: bool,
        w: i32,
        h: i32,
    ) -> Self {
        let mut g = Self::default();
        let mut main = if project {
            g.frame(w, h, maximized)
        } else {
            Rect::new(5, 98, (w - 4).max(5), (h - 34).max(98))
        };
        let extent = main.height();
        let preferred = |index: usize, span: i32, default: i32| {
            ratios[index].map_or(default, |ratio| (ratio * span as f32).round() as i32)
        };
        let upper = tabs.active(1).is_some();
        let lower = tabs.active(2).is_some();
        if upper || lower {
            let cut = preferred(
                0,
                SSplitter::child_space(main.width()),
                w - (w / 4).clamp(330, 455) - 9,
            );
            let side = SSplitter::arrange(
                main,
                EOrientation::Horizontal,
                cut,
                if project { [0, 0] } else { [480, 244] },
            );
            if project && let Some(ratio) = ratios[0] {
                let allocated = SSplitter::child_space(main.width()) as f32 * ratio;
                g.viewport_width_remainder = allocated - side.first.width() as f32;
                let other = SSplitter::child_space(main.width()) as f32 * (1. - ratio);
                g.well_width_remainders = [
                    g.viewport_width_remainder,
                    other - side.second.width() as f32,
                    other - side.second.width() as f32,
                ];
            }
            main = side.first;
            g.handles[0] = Some(side);
            if upper && lower {
                let split = SSplitter::arrange(
                    side.second,
                    EOrientation::Vertical,
                    preferred(1, SSplitter::child_space(extent), extent * 2 / 5),
                    if project { [0, 0] } else { [164, 180] },
                );
                if project && let Some(ratio) = ratios[1] {
                    let tab = slate::SDockingTabStack::<Panel>::MAJOR_DESIRED_HEIGHT;
                    let fraction = g.major.height() as f32 - tab;
                    let space = (SSplitter::child_space(extent) as f32 + fraction).max(0.);
                    // Splitters round successive origins, but the allocated sizes remain fractional.
                    g.well_height_remainders[1] = space * ratio - split.first.height() as f32;
                    g.well_height_remainders[2] =
                        space * (1. - ratio) - split.second.height() as f32;
                }
                g.wells[1] = split.first;
                g.wells[2] = split.second;
                g.handles[1] = Some(split);
            } else {
                g.wells[if upper { 1 } else { 2 }] = side.second;
            }
        }
        if project {
            if show_tabs {
                g.viewport_tab = main;
                main.min.y = (main.min.y + slate::SDockingTabStack::<FViewportTab>::MINOR_HEIGHT)
                    .min(main.max.y);
                g.viewport_tab.max.y = main.min.y;
            }
            (g.viewport_tools, main) = Geometry::viewport_rows(main);
        } else {
            main.min.y = 100;
        }
        if tabs.active(0).is_some() {
            let cut = preferred(
                2,
                SSplitter::child_space(main.height()),
                main.height() - (h / 4).clamp(150, 300),
            );
            let split = SSplitter::arrange(
                main,
                EOrientation::Vertical,
                cut,
                if project { [0, 0] } else { [160, 150] },
            );
            main = split.first;
            g.wells[0] = split.second;
            g.handles[2] = Some(split);
        }
        g.viewport = main;
        g
    }

    /// Accept a tab over a well or at a collapsed edge of the viewport.
    fn target(&self, p: Point) -> Option<usize> {
        for (i, r) in self.wells.iter().enumerate() {
            if r.contains(p) {
                if i == 1 && self.wells[2].height() == 0 && p.y >= r.max.y - 48 {
                    return Some(2);
                }
                if i == 2
                    && self.wells[1].height() == 0
                    && p.y >= r.min.y + slate::SDockingTabStack::<Panel>::MINOR_HEIGHT
                    && p.y < r.min.y + 78
                {
                    return Some(1);
                }
                return Some(i);
            }
        }
        let v = self.viewport;
        if v.contains(p) {
            if p.y >= v.max.y - 80 {
                return Some(0);
            }
            if p.x >= v.max.x - 88 {
                return Some(if p.y < v.min.y + v.height() / 2 { 1 } else { 2 });
            }
        }
        None
    }
}

use slate::layout_service::FLayoutSaveRestore;
use std::path::Path;
use ue_core::config::FConfigFile;

impl LevelLayout {
    const VIEWPORT: &'static [usize] = &[0, 0, 2];
    const VIEWPORT_ID: &'static str = "LevelEditorViewport";
    const NAME: &'static str = "LevelEditor_Layout_v1.8";
    const PANELS: [Panel; 4] = [
        Panel::Content,
        Panel::Outliner,
        Panel::Details,
        Panel::OutputLog,
    ];
    const IDS: [&'static str; 4] = [
        "ContentBrowserTab1",
        "LevelEditorSceneOutliner",
        "LevelEditorSelectionDetails",
        "OutputLog",
    ];
    const WELLS: [&'static [usize]; 3] = [&[0, 1], &[2, 0], &[2, 1]];
    const SPLITS: [(&'static [usize], [usize; 2]); 3] =
        [(&[], [0, 2]), (&[2], [0, 1]), (&[0], [0, 1])];

    /// Restore the supported two-column level editor layout from its native primary area.
    fn from_native(tree: &FLayoutSaveRestore) -> Result<Self, String> {
        for (path, orientation) in [
            (&[][..], "Orient_Horizontal"),
            (&[0][..], "Orient_Vertical"),
            (&[0, 0][..], "Orient_Horizontal"),
            (&[2][..], "Orient_Vertical"),
        ] {
            tree.check_split(path, orientation)
                .map_err(|e| format!("Unsupported editor layout: {e}"))?;
        }
        let mut layout = Self::project();
        layout.hide_viewport_tabs = tree
            .hide_tab_well(Self::VIEWPORT)
            .map_err(|e| format!("Read viewport strip: {e}"))?;
        let tabs = tree
            .tabs(Self::VIEWPORT, &[Self::VIEWPORT_ID])
            .map_err(|e| format!("Read viewport tab: {e}"))?;
        layout.viewport_open = tabs.first().ok_or("Missing viewport tab")?.1;
        for (i, (path, pair)) in Self::SPLITS.into_iter().enumerate() {
            layout.ratios[i] = Some(
                tree.ratio(path, pair)
                    .map_err(|e| format!("Restore splitter {i}: {e}"))?,
            );
        }
        let mut seen = [false; 4];
        for (well, path) in Self::WELLS.into_iter().enumerate() {
            let entries = tree
                .tabs(path, &Self::IDS)
                .map_err(|e| format!("Restore tab well {well}: {e}"))?;
            let mut foreground = None;
            for (index, (id, _, active)) in entries.iter().copied().enumerate() {
                if std::mem::replace(&mut seen[id], true) {
                    return Err(format!("Repeated panel {}", Self::IDS[id]));
                }
                let tab = Self::PANELS[id];
                layout.tabs.show(tab, true);
                layout.tabs.dock(tab, well, index);
                if active {
                    foreground = Some(tab);
                }
            }
            for (id, open, _) in entries {
                layout.tabs.show(Self::PANELS[id], open);
            }
            if let Some(tab) = foreground {
                layout.tabs.show(tab, true);
            }
        }
        if seen[..3].contains(&false) {
            return Err("Missing a supported level editor panel".into());
        }
        for (stack, path) in layout.tabs.stacks.iter_mut().zip(Self::WELLS) {
            stack.set_hidden(
                tree.hide_tab_well(path)
                    .map_err(|e| format!("Restore panel header {path:?}: {e}"))?,
            );
        }
        Ok(layout)
    }

    /// Write the current splitter coefficients and tab placement back to the loaded tree.
    fn update_native(&self, tree: &mut FLayoutSaveRestore) -> Result<(), String> {
        for (i, (path, pair)) in Self::SPLITS.into_iter().enumerate() {
            if let Some(ratio) = self.ratios[i] {
                tree.set_ratio(path, pair, ratio)
                    .map_err(|e| format!("Save splitter {i}: {e}"))?;
            }
        }
        tree.set_hide_tab_well(Self::VIEWPORT, self.hide_viewport_tabs)
            .map_err(|e| format!("Save viewport strip: {e}"))?;
        tree.update_tabs(
            &[Self::VIEWPORT],
            &[Self::VIEWPORT_ID],
            &[vec![(0, self.viewport_open, self.viewport_open)]],
        )
        .map_err(|e| format!("Save viewport tab: {e}"))?;
        let mut order = Vec::new();
        let mut include_log = self.tabs.visible(Panel::OutputLog);
        for path in Self::WELLS {
            include_log |= !tree
                .tabs(path, &["OutputLog"])
                .map_err(|e| format!("Inspect log placement: {e}"))?
                .is_empty();
        }
        let ids = if include_log {
            &Self::IDS[..]
        } else {
            &Self::IDS[..3]
        };
        for (stack, path) in self.tabs.stacks.iter().zip(Self::WELLS) {
            tree.set_hide_tab_well(path, stack.hidden())
                .map_err(|e| format!("Persist panel header {path:?}: {e}"))?;
            let mut entries = Vec::new();
            for &(tab, open) in stack.entries() {
                if tab == Panel::OutputLog && !include_log {
                    continue;
                }
                let index = Self::PANELS
                    .iter()
                    .position(|p| *p == tab)
                    .ok_or("Unknown level editor tab")?;
                entries.push((index, open, stack.foreground() == Some(tab)));
            }
            order.push(entries);
        }
        tree.update_tabs(&Self::WELLS, ids, &order)
            .map_err(|e| format!("Persist docking state: {e}"))
    }

    /// Use the level editor frame while preserving the current browser visibility and split ratios.
    pub(super) fn use_project_frame(&mut self) {
        self.project = true;
    }

    /// Start a project with the Content Browser closed and the inspector split above Details.
    pub(super) fn project() -> Self {
        let mut layout = Self {
            project: true,
            ratios: [Some(1. / 1.25), Some(0.4 / 1.4), Some(0.75 / 1.15)],
            ..Default::default()
        };
        layout.tabs.show(Panel::Content, false);
        layout
    }

    /// Resolve physical bounds from the current splitter coefficients.
    pub fn geometry(&self, w: i32, h: i32) -> Geometry {
        Geometry::arrange(
            &self.tabs,
            self.ratios,
            self.project,
            self.maximized,
            self.viewport_open && !self.hide_viewport_tabs,
            w,
            h,
        )
    }

    /// Calculate the actual result of the proposed drop without modifying the live layout.
    fn candidate(&self, w: i32, h: i32, p: Point) -> Option<(FTabManager<Panel, 3>, usize)> {
        let Gesture::Tab(tab, start) = self.gesture? else {
            return None;
        };
        if start.x.abs_diff(p.x) + start.y.abs_diff(p.y) < 5 {
            return None;
        }
        let g = self.geometry(w, h);
        let i = g.target(p)?;
        let mut proposed = self.tabs.clone();
        let r = g.wells[i];
        let index = if p.y < r.min.y + slate::SDockingTabStack::<Panel>::MINOR_HEIGHT {
            self.tabs.stacks[i].insertion(r, p.x, tab)
        } else {
            usize::MAX
        };
        proposed.dock(tab, i, index);
        Some((proposed, i))
    }

    /// Render the active tab strip, divider handles and pending drop outline.
    pub fn paint(&self, ui: &mut Canvas, g: &Geometry) {
        if self.project && self.viewport_open {
            if self.hide_viewport_tabs {
                slate::SDockingTabStack::<FViewportTab>::paint_unhide(
                    ui,
                    g.client(),
                    Action::HideViewportTabs(false),
                );
            } else {
                slate::SDockingTabStack::new(FViewportTab).paint(
                    ui,
                    g.viewport_tab,
                    |_| Action::ViewportTab(true),
                    |_| Action::ViewportTab(false),
                );
            }
        }
        for (i, &r) in g.wells.iter().enumerate() {
            if let Some(panel) = self.tabs.active(i) {
                let stack = &self.tabs.stacks[i];
                if stack.hidden() {
                    slate::SDockingTabStack::<Panel>::paint_unhide(
                        ui,
                        r,
                        Action::HidePanelTabs(panel, false),
                    );
                } else {
                    stack.paint(ui, r, Action::Tab, Action::Close);
                }
            }
        }
        for (i, s) in g.handles.iter().enumerate() {
            if let Some(s) = s {
                s.paint(
                    ui,
                    Action::Resize(i),
                    matches!(self.gesture,Some(Gesture::Divider(k,..)) if k==i),
                );
            }
        }
        if let Some(Gesture::Tab(tab, start)) = self.gesture {
            let p = ui.pointer;
            if start.x.abs_diff(p.x) + start.y.abs_diff(p.y) < 5 {
                return;
            }
            let b = ui.draw.bounds;
            let candidate = self.candidate(b.width(), b.height(), p);
            if let Some((tabs, index)) = &candidate {
                let r = Geometry::arrange(
                    tabs,
                    self.ratios,
                    self.project,
                    self.maximized,
                    self.viewport_open && !self.hide_viewport_tabs,
                    b.width(),
                    b.height(),
                )
                .wells[*index];
                let (x, y, u, v) = (r.min.x, r.min.y, r.max.x, r.max.y);
                for edge in [
                    Rect::new(x, y, u, y + 3),
                    Rect::new(x, v - 3, u, v),
                    Rect::new(x, y, x + 3, v),
                    Rect::new(u - 3, y, u, v),
                ] {
                    ui.draw.fill(edge, ACCENT);
                }
            }
            let width = slate::SDockingTabStack::<Panel>::MINOR_WIDTH;
            let height = slate::SDockingTabStack::<Panel>::MINOR_HEIGHT;
            let x = (p.x + 12).min(b.max.x - width);
            let y = (p.y + 12).min(b.max.y - height);
            ui.draw.fill(
                Rect::new(x, y, x + width, y + height),
                if candidate.is_some() {
                    ACCENT
                } else {
                    0x414141
                },
            );
            ui.label(
                Rect::new(x, y, x + width, y + height),
                tab.label().1,
                slate_core::font::FSlateFontInfo::NORMAL,
                0xffffff,
            );
        }
    }
}

impl SLevelEditor {
    /// Apply the native window placement before arranging any dock wells.
    pub fn set_window_maximized(&mut self, maximized: bool) {
        self.layout.maximized = maximized;
    }

    /// Prefer a saved layout to the external engine's default layout.
    pub fn restore_layout(&mut self, defaults: &Path, saved: &Path) -> Result<(), String> {
        self.layout_store = None;
        let local = FConfigFile::optional(saved).map_err(|e| format!("Read editor layout: {e}"))?;
        let config = match local {
            Some(local) if !local.values("EditorLayouts", LevelLayout::NAME).is_empty() => local,
            _ => FConfigFile::read(defaults).map_err(|e| format!("Read default layout: {e}"))?,
        };
        let tree = FLayoutSaveRestore::load_from_config(&config, LevelLayout::NAME)
            .map_err(|e| format!("Load level layout: {e}"))?;
        self.layout =
            LevelLayout::from_native(&tree).map_err(|e| format!("Arrange level layout: {e}"))?;
        self.layout_store = Some((tree, saved.to_owned()));
        self.layout_dirty = false;
        Ok(())
    }

    /// Flush changed layout state only after a completed editor gesture.
    pub fn save_layout(&mut self) -> Result<(), String> {
        self.save_panes()
            .map_err(|e| format!("Save viewport panes: {e}"))?;
        if !self.layout_dirty {
            return Ok(());
        }
        let Some((tree, path)) = &mut self.layout_store else {
            return Ok(());
        };
        let mut config = FConfigFile::optional(path)
            .map_err(|e| format!("Reload editor layout: {e}"))?
            .unwrap_or_default();
        self.layout
            .update_native(tree)
            .map_err(|e| format!("Update native layout: {e}"))?;
        tree.save_to_config(&mut config)
            .map_err(|e| format!("Encode editor layout: {e}"))?;
        config
            .save_settings(path)
            .map_err(|e| format!("Write editor layout: {e}"))?;
        self.layout_dirty = false;
        Ok(())
    }

    /// Resolve a panel's currently visible body and tab area.
    pub fn panel(&self, w: i32, h: i32, tab: Panel) -> Option<Rect> {
        if self.preview {
            return None;
        }
        let g = self.layout.geometry(w, h);
        g.wells
            .into_iter()
            .enumerate()
            .find(|(i, _)| self.layout.tabs.active(*i) == Some(tab))
            .map(|(_, r)| r)
    }

    /// Apply the actor Details tab's panel border consistently to layout and hit testing.
    pub(super) fn panel_body(&self, panel: Panel, area: Rect) -> Rect {
        if panel == Panel::Details
            && self.skeleton.is_none()
            && self.texture.is_none()
            && self.material.is_none()
        {
            slate::SBorder::DEFAULT_PADDING.inset(area)
        } else {
            area
        }
    }

    /// Resolve the foreground body independently of the tab strip for input and preview rendering.
    pub fn panel_content(&self, w: i32, h: i32, tab: Panel) -> Option<Rect> {
        let area = self.panel(w, h, tab)?;
        self.layout
            .tabs
            .stacks
            .iter()
            .find(|s| s.foreground() == Some(tab))
            .map(|s| self.panel_body(tab, s.content(area)))
    }

    /// Capture a tab press or remember the grab offset and pre-drag coefficients.
    pub fn begin_dock(&mut self, b: Rect, p: Point, action: Action) {
        if action == Action::ResizeDrawer
            && let Some(drawer) = self.status_bar.active_drawer()
        {
            drawer.begin_resize(p.y);
            return;
        }
        self.layout.gesture = match action {
            Action::Tab(t) if self.layout.tabs.visible(t) => {
                self.layout.tabs.show(t, true);
                Some(Gesture::Tab(t, p))
            }
            Action::ResizeColumn(widths) => Some(Gesture::Column(widths, p.x, self.label_share)),
            Action::Resize(i @ 3..=5)
                if self.panes.split && (i < 5 || self.panes.stacked_three()) =>
            {
                Some(Gesture::PaneDivider(i - 3, p, self.panes.ratio))
            }
            Action::Resize(i) => self
                .layout
                .geometry(b.width(), b.height())
                .handles
                .get(i)
                .and_then(|s| *s)
                .map(|s| Gesture::Divider(i, s.offset(p), self.layout.ratios)),
            _ => None,
        };
    }

    /// Resize relative to the parent so maximizing the window preserves the split.
    pub fn drag_dock(&mut self, b: Rect, p: Point) {
        if let Some(drawer) = self.status_bar.active_drawer()
            && drawer.resizing()
        {
            let bar = status_bar::SStatusBar::bounds(slate_core::SWindow::client_area(
                b,
                self.layout.maximized,
            ));
            drawer.resize(b, bar, p.y);
            return;
        }
        if let Some(Gesture::Column(widths, start, initial)) = self.layout.gesture {
            self.label_share = slate::SHeaderRow::resize(widths, p.x - start, initial);
            return;
        }
        if let Some(Gesture::PaneDivider(index, start, initial)) = self.layout.gesture {
            let r = self.layout.geometry(b.width(), b.height()).client();
            let secondary = self
                .panes
                .config
                .nested_split()
                .filter(|_| self.panes.stacked_three())
                .map(|(axis, _)| 1 - axis);
            let axis = if index == 2 {
                secondary.unwrap_or(0)
            } else {
                index
            };
            let length = [r.width(), r.height()][axis];
            let delta = [p.x - start.x, p.y - start.y][axis];
            if secondary == Some(axis) {
                let edges = SSplitter::resize_three(
                    length,
                    [initial[axis], initial[2]],
                    usize::from(index == 2),
                    delta,
                );
                self.panes.ratio[axis] = edges[0];
                self.panes.ratio[2] = edges[1];
            } else {
                let span = SSplitter::child_space(length).max(1);
                self.panes.ratio[index] =
                    (initial[index] + delta as f32 / span as f32).clamp(0., 1.);
            }
        }
        if let Some(Gesture::Divider(i, offset, _)) = self.layout.gesture
            && let Some(s) = self.layout.geometry(b.width(), b.height()).handles[i]
        {
            let (delta, span) = if s.axis == EOrientation::Horizontal {
                (
                    p.x - offset - s.first.min.x,
                    s.first.width() + s.second.width(),
                )
            } else {
                (
                    p.y - offset - s.first.min.y,
                    s.first.height() + s.second.height(),
                )
            };
            if let Some(share) = SSplitter::resize_share(span, delta) {
                self.layout.ratios[i] = Some(share);
            }
        }
    }

    /// Commit an accepted drop using the same geometry as its preview.
    pub fn end_dock(&mut self, b: Rect, p: Point) {
        if self
            .status_bar
            .active_drawer()
            .is_some_and(|d| d.resizing())
        {
            self.drag_dock(b, p);
            if let Some(d) = self.status_bar.active_drawer() {
                d.end_resize(false);
            }
            return;
        }
        if matches!(self.layout.gesture, Some(Gesture::PaneDivider(..))) {
            self.panes.dirty = true;
        } else if !matches!(self.layout.gesture, Some(Gesture::Column(..))) {
            self.layout_dirty |= self.layout.gesture.is_some();
        }
        self.drag_dock(b, p);
        if let Some((tabs, _)) = self.layout.candidate(b.width(), b.height(), p) {
            self.layout.tabs = tabs;
        }
        self.layout.gesture = None;
    }

    /// Discard an unfinished tab drag or restore the original divider positions.
    pub fn cancel_dock(&mut self) {
        if let Some(d) = self.status_bar.active_drawer() {
            d.end_resize(true);
        }
        if let Some(Gesture::Column(_, _, initial)) = self.layout.gesture {
            self.label_share = initial;
        }
        if let Some(Gesture::PaneDivider(_, _, ratio)) = self.layout.gesture {
            self.panes.ratio = ratio;
        }
        if let Some(Gesture::Divider(_, _, ratios)) = self.layout.gesture.take() {
            self.layout.ratios = ratios;
        }
    }
}
