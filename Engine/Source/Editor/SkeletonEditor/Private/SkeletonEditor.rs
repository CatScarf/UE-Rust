use core_uobject::package::FPackage;
use persona::FAnimationViewportClient;
use slate::{SCanvas, SScrollBar};
use slate_core::{FText, Rect, font::FSlateFontInfo as Font, layout::FMargin};
use std::path::{Path, PathBuf};
use ue_core::transform::FTransform;
use ue_engine::{
    bone_pose::{FCSPose, FSkeletonToMeshLinkup},
    reference_skeleton::FReferenceSkeleton,
    skeletal_mesh::USkeletalMesh,
    skeleton::USkeleton,
};
#[path = "SBlendSpaceGridWidget.rs"]
mod grid;
use grid::SBlendSpaceGridWidget;
#[path = "SkeletalMeshPreview.rs"]
mod surface;
#[path = "SSkeletonTree.rs"]
mod tree;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EPersonaAction {
    Select(usize),
    Branch(usize),
    Pose(i32),
    Play,
    Scrub(u8),
    Timeline,
    BlendInput,
    Surface,
    ToggleMesh,
    Orbit(i32, i32),
    Zoom(i32),
    Reset,
    Space,
}

struct FPreviewPose {
    name: String,
    local: Vec<FTransform>,
    component: Vec<FTransform>,
}

impl FPreviewPose {
    /// Freeze one evaluated reference pose for reuse across Slate frames.
    fn capture(name: String, pose: &FCSPose<'_>) -> Self {
        Self {
            name,
            local: pose.local().to_vec(),
            component: pose.component().to_vec(),
        }
    }
}

enum FPreviewAnimation {
    Clip(Box<ue_engine::anim_sequence::FAnimSequenceInstance>),
    Blend(Box<ue_engine::blend_space::FBlendSpaceInstance>),
}

impl FPreviewAnimation {
    /// Use source frames for clips and a normalized cycle for locomotion blends.
    fn last_frame(&self) -> usize {
        match self {
            Self::Clip(clip) => clip.sequence.last_frame,
            Self::Blend(blend) => blend.last_frame(),
        }
    }

    /// Advance smoothing before converting elapsed time into source frame units.
    fn advance(&mut self, delta: f64) -> f64 {
        match self {
            Self::Clip(clip) => {
                let [n, d] = clip.sequence.rate;
                delta * f64::from(n) / f64::from(d)
            }
            Self::Blend(blend) => {
                blend.update_weights(delta);
                delta * blend.last_frame() as f64 / blend.duration()
            }
        }
    }

    /// Write either one animation track set or the current weighted combination.
    fn evaluate(&mut self, frame: f64, pose: &mut FCSPose<'_>) -> Result<(), String> {
        match self {
            Self::Clip(clip) => clip
                .evaluate_pose(frame, pose, true)
                .map_err(|e| format!("Clip pose: {e}")),
            Self::Blend(blend) => blend
                .evaluate(frame / blend.last_frame().max(1) as f64, pose)
                .map_err(|e| format!("Blend pose: {e}")),
        }
    }
}

struct FSequencePreview {
    instance: FPreviewAnimation,
    frame: f64,
    playing: bool,
    last: Option<std::time::Instant>,
    dirty: bool,
}

impl FSequencePreview {
    /// Pause at a source frame and schedule evaluation only when the sample changes.
    fn seek(&mut self, frame: f64) {
        self.playing = false;
        self.last = None;
        self.dirty |= self.frame != frame;
        self.frame = frame;
    }
}

pub struct FSkeletonEditor {
    mesh: Option<surface::FSkeletalMeshPreview>,
    sequence: Option<FSequencePreview>,
    name: String,
    skeleton: FReferenceSkeleton,
    viewport: FAnimationViewportClient,
    tree: tree::SSkeletonTree,
    poses: Vec<FPreviewPose>,
    pose: usize,
    selected: usize,
    component_space: bool,
}

struct FRegions {
    title: Rect,
    controls: Rect,
    view: Rect,
    pose: Rect,
    tree: Rect,
    grid: Rect,
    selection: Rect,
    values: [Rect; 3],
}

impl FRegions {
    /// Partition the allotted Details area into a preview, hierarchy and transform inspector.
    fn arrange(r: Rect, blend: bool) -> Self {
        let row = |y: i32, h: i32| Rect::new(r.min.x, y, r.max.x, (y + h).min(r.max.y));
        let title = row(r.min.y, 24);
        let controls = row(title.max.y, 24);
        let bottom = (r.max.y - 4 * 22).max(controls.max.y);
        let space = (bottom - controls.max.y - 24).max(0);
        let view = row(controls.max.y, (space / 2).min(r.width().max(0)));
        let pose = row(view.max.y, 24);
        let grid = row(
            pose.max.y,
            if blend {
                (bottom - pose.max.y).max(0) / 2
            } else {
                0
            },
        );
        let tree = Rect::new(r.min.x, grid.max.y, r.max.x, bottom.max(grid.max.y));
        let selection = row(bottom, 22);
        let values = std::array::from_fn(|i| row(selection.max.y + i as i32 * 22, 22));
        Self {
            title,
            controls,
            view,
            pose,
            grid,
            tree,
            selection,
            values,
        }
    }
}

impl FSkeletonEditor {
    /// Resolve a named asset and read its native payload once at activation time.
    fn read<T>(
        path: &Path,
        decode: impl FnOnce(&[u8], &FPackage) -> Result<T, String>,
    ) -> Result<T, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let pkg = FPackage::read(&bytes).map_err(|e| format!("Open {}: {e}", path.display()))?;
        decode(&bytes, &pkg).map_err(|e| format!("Decode {}: {e}", path.display()))
    }

    /// Resolve a preview through project mounts and verify both the top-level object and skeleton.
    fn linked_surface(
        reference: &core_uobject::package::FSoftObjectPath,
        skeleton: &USkeleton,
        package: &str,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<surface::FSkeletalMeshPreview, String> {
        if !reference.sub_path.is_empty() {
            return Err(format!(
                "Mesh subobject {} is unsupported",
                reference.sub_path
            ));
        }
        let path = resolve(&reference.package_name)
            .map_err(|e| format!("Preview mount: {e}"))?
            .ok_or_else(|| format!("Missing mesh package {}", reference.package_name))?;
        let model = Self::read(
            &path,
            ue_engine::skeletal_mesh_model::FSkeletalMeshModel::read,
        )
        .map_err(|e| format!("Preview LOD: {e}"))?;
        if !model.mesh.name.eq_ignore_ascii_case(&reference.asset_name) {
            return Err(format!(
                "Expected mesh {}, found {}",
                reference.asset_name, model.mesh.name
            ));
        }
        if !model
            .mesh
            .skeleton
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case(package))
        {
            return Err(format!("{} does not reference {package}", model.mesh.name));
        }
        surface::FSkeletalMeshPreview::linked(model, skeleton)
            .map_err(|e| format!("Link {}: {e}", reference.asset_name))
    }

    /// Prefer the animation override and retain the bone viewport if the assigned mesh cannot load.
    fn preview_surface(
        asset: &USkeleton,
        package: &str,
        override_mesh: Option<&core_uobject::package::FSoftObjectPath>,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Option<surface::FSkeletalMeshPreview> {
        for reference in override_mesh.into_iter().chain(
            asset
                .preview_mesh
                .as_ref()
                .filter(|v| Some(*v) != override_mesh),
        ) {
            match Self::linked_surface(reference, asset, package, resolve) {
                Ok(mesh) => return Some(mesh),
                Err(error) => {
                    tracing::warn!(mesh=%reference.asset_name,reason=%error,"Unable to attach preview mesh")
                }
            }
        }
        None
    }

    /// Build a hierarchy and cache reference and retarget poses from the active project mounts.
    pub fn open(
        path: &Path,
        class: &str,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        let mut sequence = None;
        let mut surface = None;
        let (name, skeleton, poses) = match class {
            "BlendSpace" | "BlendSpace1D" | "AimOffsetBlendSpace" | "AimOffsetBlendSpace1D" => {
                let data = Self::read(path, ue_engine::blend_space::UBlendSpace::read)
                    .map_err(|e| format!("Blend space: {e}"))?;
                let target = resolve(&data.skeleton)
                    .map_err(|e| format!("Blend skeleton mount: {e}"))?
                    .ok_or_else(|| format!("Missing {}", data.skeleton))?;
                let asset = Self::read(&target, USkeleton::read)
                    .map_err(|e| format!("Read blend skeleton: {e}"))?;
                surface = Self::preview_surface(
                    &asset,
                    &data.skeleton,
                    data.preview_mesh.as_ref(),
                    &resolve,
                );
                let name = data.name.clone();
                let skeleton = asset.reference_skeleton;
                let mut instance = data
                    .bind(&skeleton, |package| {
                        let clip = resolve(package)
                            .map_err(|e| format!("Clip mount: {e}"))?
                            .ok_or_else(|| format!("Missing {package}"))?;
                        Self::read(&clip, ue_engine::anim_sequence::UAnimSequence::read)
                            .map_err(|e| format!("Read {package}: {e}"))
                    })
                    .map_err(|e| format!("Bind {name}: {e}"))?;
                let mut pose = FCSPose::new(&skeleton);
                instance
                    .evaluate(0., &mut pose)
                    .map_err(|e| format!("Initial blend: {e}"))?;
                let preview =
                    FPreviewPose::capture(format!("0 / {}", instance.last_frame()), &pose);
                sequence = Some(FSequencePreview {
                    instance: FPreviewAnimation::Blend(Box::new(instance)),
                    frame: 0.,
                    playing: false,
                    last: None,
                    dirty: false,
                });
                (name, skeleton, vec![preview])
            }
            "AnimSequence" => {
                let data = Self::read(path, ue_engine::anim_sequence::UAnimSequence::read)
                    .map_err(|e| format!("Animation source: {e}"))?;
                let target = resolve(&data.skeleton)
                    .map_err(|e| format!("Animation skeleton mount: {e}"))?
                    .ok_or_else(|| format!("Missing {}", data.skeleton))?;
                let asset = Self::read(&target, USkeleton::read)
                    .map_err(|e| format!("Preview skeleton: {e}"))?;
                surface = Self::preview_surface(
                    &asset,
                    &data.skeleton,
                    data.preview_mesh.as_ref(),
                    &resolve,
                );
                let name = data.name.clone();
                let skeleton = asset.reference_skeleton;
                let mut instance = data
                    .bind(&skeleton)
                    .map_err(|e| format!("Bind {name}: {e}"))?;
                let mut pose = FCSPose::new(&skeleton);
                instance
                    .evaluate_pose(0., &mut pose, true)
                    .map_err(|e| format!("First frame of {name}: {e}"))?;
                let preview =
                    FPreviewPose::capture(format!("0 / {}", instance.sequence.last_frame), &pose);
                sequence = Some(FSequencePreview {
                    instance: FPreviewAnimation::Clip(Box::new(instance)),
                    frame: 0.,
                    playing: false,
                    last: None,
                    dirty: false,
                });
                (name, skeleton, vec![preview])
            }
            "Skeleton" => {
                let (asset, package) = Self::read(path, |bytes, pkg| {
                    USkeleton::read(bytes, pkg)
                        .map(|a| (a, pkg.summary.name.clone()))
                        .map_err(|e| format!("Skeleton data: {e}"))
                })
                .map_err(|e| format!("Skeleton preview: {e}"))?;
                surface = Self::preview_surface(&asset, &package, None, &resolve);
                let poses = Self::poses(&asset.reference_skeleton, Some(&asset), false)
                    .map_err(|e| format!("Skeleton poses: {e}"))?;
                (asset.name, asset.reference_skeleton, poses)
            }
            "SkeletalMesh" => {
                let mut mesh=Self::read(path,|bytes,pkg|{
                    match ue_engine::skeletal_mesh_model::FSkeletalMeshModel::read(bytes,pkg){
                        Ok(model)=>{
                            surface=Some(surface::FSkeletalMeshPreview::new(&model).map_err(|e|format!("Prepare preview: {e}"))?);
                            Ok(model.mesh)
                        }
                        Err(e)=>{
                            tracing::warn!(reason=%e,"Imported geometry unavailable, using bone hierarchy");
                            USkeletalMesh::read(bytes,pkg).map_err(|e|format!("Read mesh hierarchy: {e}"))
                        }
                    }
                }).map_err(|e|format!("Mesh preview: {e}"))?;
                let source = if let Some(target) = &mesh.skeleton {
                    let location =
                        resolve(target).map_err(|e| format!("Skeleton mount {target}: {e}"))?;
                    location
                        .map(|p| Self::read(&p, USkeleton::read))
                        .transpose()
                        .map_err(|e| format!("Linked skeleton: {e}"))?
                } else {
                    None
                };
                if let Some(asset) = &source {
                    mesh.bind(asset)
                        .map_err(|e| format!("Attach preview: {e}"))?
                }
                let poses = Self::poses(&mesh.reference_skeleton, source.as_ref(), true)
                    .map_err(|e| format!("Mesh poses: {e}"))?;
                (mesh.name, mesh.reference_skeleton, poses)
            }
            _ => return Err(format!("Unsupported preview type {class}")),
        };
        if skeleton.bones().is_empty() {
            return Err(format!("No bones in {name}"));
        }
        let tree = tree::SSkeletonTree::new(&skeleton);
        Ok(Self {
            name,
            skeleton,
            poses,
            tree,
            viewport: Default::default(),
            pose: 0,
            mesh: surface,
            sequence,
            selected: 0,
            component_space: false,
        })
    }

    /// Transfer authored retarget sources into the displayed bone index space.
    fn poses(
        reference: &FReferenceSkeleton,
        asset: Option<&USkeleton>,
        remap: bool,
    ) -> Result<Vec<FPreviewPose>, String> {
        let mut displayed = FCSPose::new(reference);
        let mut poses = vec![FPreviewPose::capture(
            FText::by_key("PersonaViewportToolbar", "ReferencePose", "Reference Pose").to_string(),
            &displayed,
        )];
        let Some(asset) = asset else { return Ok(poses) };
        let mut source = FCSPose::new(&asset.reference_skeleton);
        let link = if remap {
            Some(
                FSkeletonToMeshLinkup::build(&asset.reference_skeleton, reference)
                    .map_err(|e| format!("Preview link: {e}"))?,
            )
        } else {
            None
        };
        for pose in asset.anim_retarget_sources.values() {
            source
                .set_pose(&pose.reference_pose)
                .map_err(|e| format!("Pose {}: {e}", pose.pose_name))?;
            let current = if let Some(link) = &link {
                link.transfer(&source, &mut displayed)
                    .map_err(|e| format!("Preview transfer: {e}"))?;
                &displayed
            } else {
                &source
            };
            poses.push(FPreviewPose::capture(pose.pose_name.clone(), current));
        }
        Ok(poses)
    }

    /// Retain the interactive hierarchy when external preview shaders are unavailable.
    pub fn use_bone_preview(&mut self) {
        self.mesh = None;
    }

    /// Prepare the mesh viewport only if this asset and backend support indexed rendering.
    pub fn mesh_preview(&mut self, rect: Rect) -> Result<Option<rhi::FRHIMeshPreview>, String> {
        let Some(mesh) = self.mesh.as_mut().filter(|m| m.enabled) else {
            return Ok(None);
        };
        mesh.request(
            &self.viewport,
            rect,
            self.pose,
            self.selected,
            &self.poses[self.pose].component,
        )
        .map(Some)
        .map_err(|e| format!("{} surface: {e}", self.name))
    }

    /// Pause and seek from the full Slate track, retaining fractional frames during a drag.
    pub fn scrub_track(&mut self, track: Rect, x: i32) {
        let Some(sequence) = &mut self.sequence else {
            return;
        };
        let width = (track.width() - 1).max(1);
        let position = x.saturating_sub(track.min.x).clamp(0, width);
        sequence
            .seek(f64::from(position) / f64::from(width) * sequence.instance.last_frame() as f64);
    }

    /// Apply tree, preview and space changes without reloading the package.
    pub fn execute(&mut self, action: EPersonaAction) {
        match action {
            EPersonaAction::ToggleMesh => {
                if let Some(mesh) = &mut self.mesh {
                    mesh.enabled = !mesh.enabled
                }
            }
            EPersonaAction::Surface | EPersonaAction::Timeline | EPersonaAction::BlendInput => {}
            EPersonaAction::Select(i) => {
                if i < self.skeleton.bones().len() {
                    self.selected = i;
                    self.tree.reveal(&self.skeleton, i)
                }
            }
            EPersonaAction::Branch(i) => self.tree.toggle(i),
            EPersonaAction::Play => {
                if let Some(s) = &mut self.sequence {
                    s.playing = !s.playing;
                    s.last = None
                }
            }
            EPersonaAction::Scrub(percent) => {
                if let Some(s) = &mut self.sequence {
                    s.seek(
                        (f64::from(percent.min(100)) * s.instance.last_frame() as f64 / 100.)
                            .round(),
                    );
                }
            }
            EPersonaAction::Pose(n) => {
                if let Some(s) = &mut self.sequence {
                    let count = (s.instance.last_frame() + 1) as f64;
                    s.seek((s.frame.round() + f64::from(n)).rem_euclid(count));
                    return;
                }
                self.pose =
                    (self.pose as i64 + i64::from(n)).rem_euclid(self.poses.len() as i64) as usize
            }
            EPersonaAction::Orbit(y, p) => self.viewport.orbit(y, p),
            EPersonaAction::Zoom(n) => self.viewport.zoom(n),
            EPersonaAction::Reset => self.viewport = Default::default(),
            EPersonaAction::Space => self.component_space = !self.component_space,
        }
    }

    /// Advance the preview clock only while its editor has focus.
    pub fn tick(&mut self, now: std::time::Instant, focused: bool) -> Result<bool, String> {
        let Some(s) = &mut self.sequence else {
            return Ok(false);
        };
        let active = s.playing && focused;
        if active {
            if let Some(previous) = s.last.replace(now) {
                let delta = now.saturating_duration_since(previous).as_secs_f64();
                let end = s.instance.last_frame() as f64;
                if delta > 0. && end > 0. {
                    s.frame = (s.frame + s.instance.advance(delta)).rem_euclid(end);
                    s.dirty = true;
                }
            }
        } else {
            s.last = None
        }
        if s.dirty {
            let preview = &mut self.poses[0];
            FCSPose::evaluate_into(
                &self.skeleton,
                &mut preview.local,
                &mut preview.component,
                |pose| {
                    s.instance
                        .evaluate(s.frame, pose)
                        .map_err(|e| format!("Sample frame {}: {e}", s.frame))
                },
            )
            .map_err(|e| format!("Preview {}: {e}", self.name))?;
            preview.name = format!("{:.1} / {}", s.frame, s.instance.last_frame());
            if let Some(mesh) = &mut self.mesh {
                mesh.invalidate()
            }
            s.dirty = false;
        }
        Ok(active)
    }

    /// Relinquish selection tracking when the hierarchy is scrolled manually.
    pub fn manual_scroll(&mut self) {
        self.tree.manual_scroll()
    }

    /// Expose the preview graph only for assets with authored blend samples.
    pub fn blend_space(&self) -> Option<&ue_engine::blend_space::FBlendSpaceInstance> {
        match &self.sequence.as_ref()?.instance {
            FPreviewAnimation::Blend(blend) => Some(blend),
            _ => None,
        }
    }

    /// Sample immediately while paused and use the authored smoothing rate during playback.
    pub fn set_blend_input(&mut self, rect: Rect, point: slate_core::Point) {
        let Some(sequence) = &mut self.sequence else {
            return;
        };
        let FPreviewAnimation::Blend(blend) = &mut sequence.instance else {
            return;
        };
        let input = SBlendSpaceGridWidget::input(blend, rect, point);
        match blend.set_input(input, !sequence.playing) {
            Ok(()) => sequence.dirty = true,
            Err(error) => tracing::warn!(%error,"Invalid animation blend input"),
        }
    }

    /// Supply identical scroll geometry to painting and event routing.
    pub fn scrollbar(&self, r: Rect, offset: i32) -> SScrollBar {
        self.tree.scrollbar(
            FRegions::arrange(r, self.blend_space().is_some()).tree,
            offset,
        )
    }

    /// Inspect the selected bone and current pose without drawing a frame.
    pub fn selection(&self) -> (&str, &str, FTransform) {
        let pose = &self.poses[self.pose];
        let transforms = if self.component_space {
            &pose.component
        } else {
            &pose.local
        };
        (
            &self.skeleton.bones()[self.selected].name,
            &pose.name,
            transforms[self.selected],
        )
    }

    /// Draw the current skeleton preview and the matching hierarchy and transform rows.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        offset: i32,
        action: fn(EPersonaAction) -> A,
        scroll: A,
    ) {
        if r.width() < 32 || r.height() < 24 {
            return;
        }
        let saved = ui.draw.clip;
        let mut clip = r;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        let layout = FRegions::arrange(r, self.blend_space().is_some());
        ui.draw.fill(r, slate::PANEL);
        let title = FText::by_key(
            "SkeletonTreeSummoner",
            "SkeletonTreeTabTitle",
            "Skeleton Tree",
        );
        ui.label(
            FMargin::symmetric(6, 0).inset(layout.title),
            &format!(
                "{title}    {}  ({})",
                self.name,
                self.skeleton.bones().len()
            ),
            Font::NORMAL,
            slate::FG,
        );
        let controls = [
            ("←", EPersonaAction::Orbit(-15, 0)),
            ("→", EPersonaAction::Orbit(15, 0)),
            ("↑", EPersonaAction::Orbit(0, 15)),
            ("↓", EPersonaAction::Orbit(0, -15)),
            ("−", EPersonaAction::Zoom(-1)),
            ("+", EPersonaAction::Zoom(1)),
            ("↺", EPersonaAction::Reset),
            ("◇", EPersonaAction::ToggleMesh),
        ];
        let controls = &controls[..controls.len() - usize::from(self.mesh.is_none())];
        for (i, (label, op)) in controls.iter().enumerate() {
            let x = |n: usize| r.min.x + r.width() * n as i32 / controls.len() as i32;
            ui.button(
                Rect::new(x(i), layout.controls.min.y, x(i + 1), layout.controls.max.y),
                label,
                action(*op),
                *op == EPersonaAction::ToggleMesh && self.mesh.as_ref().is_some_and(|m| m.enabled),
            );
        }
        let pose = &self.poses[self.pose];
        if self.mesh.as_ref().is_some_and(|m| m.enabled) {
            ui.draw.fill(layout.view, slate::RECESSED);
            ui.hit(layout.view, action(EPersonaAction::Surface));
        } else {
            self.viewport.draw_bones(
                ui,
                layout.view,
                &self.skeleton,
                &pose.component,
                self.selected,
                |i| action(EPersonaAction::Select(i)),
            );
        }
        let row = layout.pose;
        let mut label = row;
        if self.poses.len() > 1 || self.sequence.is_some() {
            let width = row.height().min(row.width() / 3);
            label.min.x += width;
            label.max.x -= width;
            ui.button(
                Rect::new(row.min.x, row.min.y, label.min.x, row.max.y),
                "<",
                action(EPersonaAction::Pose(-1)),
                false,
            );
            ui.button(
                Rect::new(label.max.x, row.min.y, row.max.x, row.max.y),
                ">",
                action(EPersonaAction::Pose(1)),
                false,
            );
        }
        if let Some(s) = &self.sequence {
            let play = Rect::new(
                label.min.x,
                label.min.y,
                (label.min.x + row.height()).min(label.max.x),
                label.max.y,
            );
            ui.button(
                play,
                if s.playing { "Ⅱ" } else { "▶" },
                action(EPersonaAction::Play),
                s.playing,
            );
            label.min.x = play.max.x;
            let track = Rect::new(label.min.x, label.max.y - 4, label.max.x, label.max.y);
            let fraction = s.frame / (s.instance.last_frame().max(1) as f64);
            let end = track.min.x + (fraction * f64::from(track.width())).round() as i32;
            ui.draw.fill(track, slate::RECESSED);
            ui.draw.fill(
                Rect::new(track.min.x, track.min.y, end, track.max.y),
                slate::ACCENT,
            );
            if label.width() > 0 {
                ui.hit(label, action(EPersonaAction::Timeline));
            }
        }
        ui.label(label, &pose.name, Font::NORMAL, slate::FG);
        if let Some(blend) = self.blend_space() {
            SBlendSpaceGridWidget::paint(ui, layout.grid, blend, action(EPersonaAction::BlendInput))
        }
        let bar = self.scrollbar(r, offset);
        self.tree
            .paint(ui, layout.tree, &self.skeleton, self.selected, bar, action);
        bar.paint(ui, scroll);
        self.paint_transform(ui, &layout, action(EPersonaAction::Space));
        ui.draw.set_clip(saved);
    }

    /// Show XYZ and roll, pitch, yaw values in the chosen coordinate space.
    fn paint_transform<A: Copy>(&self, ui: &mut SCanvas<A>, layout: &FRegions, space: A) {
        let (name, _, transform) = self.selection();
        let label = if self.component_space {
            "Component Space".to_owned()
        } else {
            FText::by_key("UnrealEdViewportToolbar", "COORD_Local", "Local Space").to_string()
        };
        ui.button(
            layout.selection,
            &format!("{name}    {label}"),
            space,
            self.component_space,
        );
        let [p, y, r] = transform.rotation.rotator();
        for (row, (key, [x, y, z])) in layout.values.iter().zip([
            ("Location", transform.translation),
            ("Rotation", [r, p, y]),
            ("Scale", transform.scale),
        ]) {
            let caption = FText::by_key("FComponentTransformDetails", key, key);
            ui.label(
                FMargin::symmetric(6, 0).inset(*row),
                &format!("{caption}    {x:.2}    {y:.2}    {z:.2}"),
                Font::NORMAL,
                slate::FG,
            );
        }
    }
}
