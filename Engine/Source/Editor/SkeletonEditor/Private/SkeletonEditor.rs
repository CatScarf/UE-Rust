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
#[path = "SSkeletonTree.rs"]
mod tree;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EPersonaAction {
    Select(usize),
    Branch(usize),
    Pose(i32),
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

pub struct FSkeletonEditor {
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
    selection: Rect,
    values: [Rect; 3],
}

impl FRegions {
    /// Partition the allotted Details area into a preview, hierarchy and transform inspector.
    fn arrange(r: Rect) -> Self {
        let row = |y: i32, h: i32| Rect::new(r.min.x, y, r.max.x, (y + h).min(r.max.y));
        let title = row(r.min.y, 24);
        let controls = row(title.max.y, 24);
        let bottom = (r.max.y - 4 * 22).max(controls.max.y);
        let space = (bottom - controls.max.y - 24).max(0);
        let view = row(controls.max.y, (space / 2).min(r.width().max(0)));
        let pose = row(view.max.y, 24);
        let tree = Rect::new(r.min.x, pose.max.y, r.max.x, bottom.max(pose.max.y));
        let selection = row(bottom, 22);
        let values = std::array::from_fn(|i| row(selection.max.y + i as i32 * 22, 22));
        Self {
            title,
            controls,
            view,
            pose,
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

    /// Build a hierarchy and cache reference and retarget poses from the active project mounts.
    pub fn open(
        path: &Path,
        class: &str,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        let (name, skeleton, poses) = match class {
            "Skeleton" => {
                let asset = Self::read(path, USkeleton::read)
                    .map_err(|e| format!("Skeleton preview: {e}"))?;
                let poses = Self::poses(&asset.reference_skeleton, Some(&asset), false)
                    .map_err(|e| format!("Skeleton poses: {e}"))?;
                (asset.name, asset.reference_skeleton, poses)
            }
            "SkeletalMesh" => {
                let mut mesh = Self::read(path, USkeletalMesh::read)
                    .map_err(|e| format!("Mesh preview: {e}"))?;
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

    /// Apply tree, preview and space changes without reloading the package.
    pub fn execute(&mut self, action: EPersonaAction) {
        match action {
            EPersonaAction::Select(i) => {
                if i < self.skeleton.bones().len() {
                    self.selected = i;
                    self.tree.reveal(&self.skeleton, i)
                }
            }
            EPersonaAction::Branch(i) => self.tree.toggle(i),
            EPersonaAction::Pose(n) => {
                self.pose =
                    (self.pose as i64 + i64::from(n)).rem_euclid(self.poses.len() as i64) as usize
            }
            EPersonaAction::Orbit(y, p) => self.viewport.orbit(y, p),
            EPersonaAction::Zoom(n) => self.viewport.zoom(n),
            EPersonaAction::Reset => self.viewport = Default::default(),
            EPersonaAction::Space => self.component_space = !self.component_space,
        }
    }

    /// Relinquish selection tracking when the hierarchy is scrolled manually.
    pub fn manual_scroll(&mut self) {
        self.tree.manual_scroll()
    }

    /// Supply identical scroll geometry to painting and event routing.
    pub fn scrollbar(&self, r: Rect, offset: i32) -> SScrollBar {
        self.tree.scrollbar(FRegions::arrange(r).tree, offset)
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
        let layout = FRegions::arrange(r);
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
        ];
        for (i, (label, op)) in controls.iter().enumerate() {
            let x = |n: usize| r.min.x + r.width() * n as i32 / controls.len() as i32;
            ui.button(
                Rect::new(x(i), layout.controls.min.y, x(i + 1), layout.controls.max.y),
                label,
                action(*op),
                false,
            );
        }
        let pose = &self.poses[self.pose];
        self.viewport.draw_bones(
            ui,
            layout.view,
            &self.skeleton,
            &pose.component,
            self.selected,
            |i| action(EPersonaAction::Select(i)),
        );
        let row = layout.pose;
        let mut label = row;
        if self.poses.len() > 1 {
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
        ui.label(label, &pose.name, Font::NORMAL, slate::FG);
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
