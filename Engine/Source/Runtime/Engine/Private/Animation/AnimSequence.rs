use crate::{bone_pose::FCSPose, reference_skeleton::FReferenceSkeleton};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, transform::FTransform};

#[path = "AnimDataModel.rs"]
mod model;
pub use model::FBoneAnimationTrack;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ERootMotionRootLock {
    #[default]
    RefPose,
    AnimFirstFrame,
    Zero,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FRootMotionSettings {
    pub enabled: bool,
    pub force_lock: bool,
    pub normalized_scale: bool,
    pub root_lock: ERootMotionRootLock,
}

impl FRootMotionSettings {
    /// Read the serialized root motion switches independently of the active preview mode.
    fn read(package: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let flag = |key: &str| -> Result<bool, String> {
            let Some(field) = fields.iter().find(|t| t.name == key) else {
                return Ok(false);
            };
            if !field.types.first().is_some_and(|ty| ty == "BoolProperty") {
                return Err(format!("Invalid {key} type"));
            }
            Ok(field.flags & 0x10 != 0)
        };
        let mut root_lock = ERootMotionRootLock::RefPose;
        if let Some(field) = fields.iter().find(|f| f.name == "RootMotionRootLock") {
            let key = package
                .names
                .resolve(&mut FArchive::new(field.data))
                .map_err(|e| format!("Root lock enum: {e}"))?;
            root_lock = match key.rsplit("::").next() {
                Some("RefPose") => ERootMotionRootLock::RefPose,
                Some("AnimFirstFrame") => ERootMotionRootLock::AnimFirstFrame,
                Some("Zero") => ERootMotionRootLock::Zero,
                _ => return Err(format!("Unknown root lock {key}")),
            };
        }
        Ok(Self {
            enabled: flag("bEnableRootMotion").map_err(|e| format!("Root motion switch: {e}"))?,
            force_lock: flag("bForceRootLock").map_err(|e| format!("Force lock switch: {e}"))?,
            normalized_scale: flag("bUseNormalizedRootMotionScale")
                .map_err(|e| format!("Root scale switch: {e}"))?,
            root_lock,
        })
    }
}

pub struct UAnimSequence {
    pub mesh_space_base: Option<crate::blend_space::EAdditiveBasePoseType>,
    pub marker_data: crate::anim_sync::FMarkerSyncData,
    pub root_motion: FRootMotionSettings,
    pub preview_mesh: Option<core_uobject::package::FSoftObjectPath>,
    pub name: String,
    pub skeleton: String,
    pub tracks: Vec<FBoneAnimationTrack>,
    pub rate: [i32; 2],
    pub length: f64,
    pub last_frame: usize,
    step: bool,
}

struct FSequencePackage<'a> {
    bytes: &'a [u8],
    package: &'a FPackage,
}

impl<'a> FSequencePackage<'a> {
    /// Follow a positive object reference and enforce its exported class.
    fn fields(&self, index: i32, class: &str) -> Result<Vec<FPropertyTag<'a>>, String> {
        let id = usize::try_from(index)
            .map_err(|e| format!("Expected local {class}: {e}"))?
            .checked_sub(1)
            .ok_or_else(|| format!("Null {class}"))?;
        let export = self
            .package
            .exports
            .get(id)
            .ok_or_else(|| format!("Unknown {class} index {index}"))?;
        let actual = self
            .package
            .object(export.class)
            .map_err(|e| format!("Resolve {class}: {e}"))?;
        if actual != class {
            return Err(format!("Expected {class}, got {actual}"));
        }
        FPropertyTag::read(self.bytes, self.package, export)
            .map_err(|e| format!("Read {class} export {index}: {e}"))
    }

    /// Fetch the raw value for a required tagged property.
    fn data(fields: &[FPropertyTag<'a>], name: &str) -> Result<&'a [u8], String> {
        fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.data)
            .ok_or_else(|| format!("Missing {name}"))
    }

    /// Read one signed scalar or package reference.
    fn scalar(fields: &[FPropertyTag<'a>], name: &str) -> Result<i32, String> {
        let data = Self::data(fields, name).map_err(|e| format!("Scalar field: {e}"))?;
        Ok(i32::from_le_bytes(
            data.try_into()
                .map_err(|e| format!("Invalid {name}: {e}"))?,
        ))
    }

    /// Extract a single active FK track or section without silently merging animation layers.
    fn single(fields: &[FPropertyTag<'a>], key: &str) -> Result<i32, String> {
        let mut ar =
            FArchive::new(Self::data(fields, key).map_err(|e| format!("Object list: {e}"))?);
        let n = ar.count(key).map_err(|e| format!("Read {key} size: {e}"))?;
        if n != 1 {
            return Err(format!("Expected one {key} entry, found {n}"));
        }
        ar.i32(key)
            .map_err(|e| format!("Read {key} reference: {e}"))
    }

    /// Read a reflected frame rate including the implicit unit denominator.
    fn frame_rate(&self, fields: &[FPropertyTag<'a>], key: &str) -> Result<[i32; 2], String> {
        let data = Self::data(fields, key).map_err(|e| format!("Rate field: {e}"))?;
        let values = FPropertyTag::fields(
            &mut FArchive::new(data),
            &self.package.names,
            self.package.summary.ue5,
        )
        .map_err(|e| format!("Rate {key}: {e}"))?;
        let n = Self::scalar(&values, "Numerator").map_err(|e| format!("Rate numerator: {e}"))?;
        let d = if values.iter().any(|v| v.name == "Denominator") {
            Self::scalar(&values, "Denominator").map_err(|e| format!("Rate denominator: {e}"))?
        } else {
            1
        };
        if n <= 0 || d <= 0 {
            return Err(format!("Invalid rate {n}/{d}"));
        }
        Ok([n, d])
    }

    /// Follow the data model's movie scene and its control-rig parameter track.
    fn scene(&self, fields: &[FPropertyTag<'a>]) -> Result<Vec<FPropertyTag<'a>>, String> {
        let model = Self::scalar(fields, "DataModelInterface")
            .map_err(|e| format!("Sequence model: {e}"))?;
        let model = self
            .fields(model, "AnimationSequencerDataModel")
            .map_err(|e| format!("Load data model: {e}"))?;
        let index = Self::scalar(&model, "MovieScene").map_err(|e| format!("Model scene: {e}"))?;
        self.fields(index, "MovieScene")
            .map_err(|e| format!("Load scene: {e}"))
    }

    /// Decode baked direct-mode FK channels from the referenced section.
    fn tracks(&self, scene: &[FPropertyTag<'a>]) -> Result<Vec<FBoneAnimationTrack>, String> {
        let index = Self::single(scene, "Tracks").map_err(|e| format!("Scene tracks: {e}"))?;
        let track = self
            .fields(index, "MovieSceneControlRigParameterTrack")
            .map_err(|e| format!("Rig track: {e}"))?;
        let section =
            Self::single(&track, "Sections").map_err(|e| format!("Track sections: {e}"))?;
        let params = self
            .fields(section, "MovieSceneControlRigParameterSection")
            .map_err(|e| format!("Rig section: {e}"))?;
        let control =
            Self::scalar(&params, "ControlRig").map_err(|e| format!("Control rig: {e}"))?;
        let rig = self
            .fields(control, "FKControlRig")
            .map_err(|e| format!("FK linkage: {e}"))?;
        let mode = Self::data(&rig, "ApplyMode").map_err(|e| format!("Rig apply mode: {e}"))?;
        let mode = self
            .package
            .names
            .resolve(&mut FArchive::new(mode))
            .map_err(|e| format!("Rig mode name: {e}"))?;
        if !mode.ends_with("::Direct") {
            return Err(format!("Unsupported control rig mode {mode}"));
        }
        let data = params
            .iter()
            .find(|t| t.name == "TransformParameterNamesAndCurves")
            .ok_or("Missing transform curves")?;
        let rows = data
            .structures(
                &self.package.names,
                self.package.summary.ue5,
                "TransformParameterNameAndCurves",
            )
            .map_err(|e| format!("Transform parameters: {e}"))?;
        if rows.is_empty() {
            return Err("No animated bone tracks".into());
        }
        rows.iter()
            .enumerate()
            .map(|(i, row)| {
                FBoneAnimationTrack::read(row, self.package).map_err(|e| format!("Track {i}: {e}"))
            })
            .collect()
    }
}

impl UAnimSequence {
    /// Load editor animation sources through native export references.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let src = FSequencePackage { bytes, package };
        let (id, asset) = package
            .exports
            .iter()
            .enumerate()
            .find(|(_, e)| e.asset && e.outer == 0)
            .ok_or("Missing animation asset")?;
        let fields = src
            .fields((id + 1) as i32, "AnimSequence")
            .map_err(|e| format!("Animation export: {e}"))?;
        let reference = FSequencePackage::scalar(&fields, "Skeleton")
            .map_err(|e| format!("Animation skeleton: {e}"))?;
        let skeleton = package
            .imported_package(reference)
            .map_err(|e| format!("Resolve animation skeleton: {e}"))?
            .ok_or("No skeleton assigned")?
            .to_owned();
        let bits = FSequencePackage::scalar(&fields, "SequenceLength")
            .map_err(|e| format!("Animation length: {e}"))?;
        let length = f64::from(f32::from_bits(bits as u32));
        let scene = src
            .scene(&fields)
            .map_err(|e| format!("Animation scene: {e}"))?;
        let rate = src
            .frame_rate(&scene, "TickResolution")
            .map_err(|e| format!("Animation timebase: {e}"))?;
        let frames = length * f64::from(rate[0]) / f64::from(rate[1]);
        if !frames.is_finite() || frames <= 0. || frames > f64::from(i32::MAX) {
            return Err(format!("Invalid sequence duration {length}"));
        }
        let tracks = src
            .tracks(&scene)
            .map_err(|e| format!("Animation channels: {e}"))?;
        let step = if let Some(field) = fields.iter().find(|f| f.name == "Interpolation") {
            let mode = package
                .names
                .resolve(&mut FArchive::new(field.data))
                .map_err(|e| format!("Interpolation mode: {e}"))?;
            mode.ends_with("Step")
        } else {
            false
        };
        Ok(Self {
            name: asset.name.clone(),
            mesh_space_base: crate::blend_space::EAdditiveBasePoseType::read(package, &fields)
                .map_err(|e| format!("Additive animation: {e}"))?,
            marker_data: crate::anim_sync::FMarkerSyncData::read(package, &fields, length)
                .map_err(|e| format!("Sequence markers: {e}"))?,
            root_motion: FRootMotionSettings::read(package, &fields)
                .map_err(|e| format!("Root motion: {e}"))?,
            preview_mesh: crate::skeleton::USkeleton::preview_mesh(bytes, package, &fields)
                .map_err(|e| format!("Animation preview reference: {e}"))?,
            skeleton,
            tracks,
            rate,
            length,
            last_frame: frames.round() as usize,
            step,
        })
    }

    /// Resolve track names once per skeleton, retaining bind transforms on unanimated bones.
    pub fn bind(self, reference: &FReferenceSkeleton) -> Result<FAnimSequenceInstance, String> {
        let mut slots = Vec::with_capacity(self.tracks.len());
        let mut used = vec![false; reference.raw_count()];
        for track in &self.tracks {
            let index = reference
                .find_bone_index(&track.name)
                .filter(|&i| i < reference.raw_count())
                .ok_or_else(|| format!("Unmapped control {}", track.name))?;
            if std::mem::replace(&mut used[index], true) {
                return Err(format!("Duplicate track {}", track.name));
            }
            slots.push(index);
        }
        let bind = reference.ref_bone_pose()[..reference.raw_count()].to_vec();
        let reference_root = *bind.first().ok_or("Missing reference root")?;
        let root_track = slots.iter().position(|&i| i == 0);
        let first_root = if let Some(i) = root_track {
            self.tracks[i]
                .sample(0., reference_root)
                .map_err(|e| format!("Root at start: {e}"))?
        } else {
            reference_root
        };
        Ok(FAnimSequenceInstance {
            root_track,
            first_root,
            sequence: self,
            slots,
            from: bind.clone(),
            to: bind.clone(),
            bind,
            previous: None,
        })
    }
}

pub struct FAnimSequenceInstance {
    root_track: Option<usize>,
    first_root: FTransform,
    pub sequence: UAnimSequence,
    slots: Vec<usize>,
    bind: Vec<FTransform>,
    from: Vec<FTransform>,
    to: Vec<FTransform>,
    previous: Option<usize>,
}

impl FAnimSequenceInstance {
    /// Sample the authored root before pose locking, in source frame units.
    pub fn root_track_transform(&self, frame: f64) -> Result<FTransform, String> {
        if !frame.is_finite() {
            return Err("Nonfinite root motion sample".into());
        }
        let Some(i) = self.root_track else {
            return Ok(self.bind[0]);
        };
        let frame = frame.clamp(0., self.sequence.last_frame as f64);
        let a = frame.floor();
        let b = (a + 1.).min(self.sequence.last_frame as f64);
        let track = &self.sequence.tracks[i];
        let first = track
            .sample(a, self.bind[0])
            .map_err(|e| format!("Root key {a}: {e}"))?;
        if a == b || frame == a {
            return Ok(first);
        }
        let second = track
            .sample(b, self.bind[0])
            .map_err(|e| format!("Root key {b}: {e}"))?;
        let alpha = if self.sequence.step {
            frame.fract().round()
        } else {
            frame.fract()
        };
        FCSPose::interpolate(first, second, alpha).map_err(|e| format!("Root blend: {e}"))
    }

    /// Extract one continuous motion interval in the source root's coordinate system.
    pub fn extract_root_motion_from_range(
        &self,
        start: f64,
        end: f64,
    ) -> Result<FTransform, String> {
        let mut from = self
            .root_track_transform(start)
            .map_err(|e| format!("Root range start: {e}"))?;
        let mut to = self
            .root_track_transform(end)
            .map_err(|e| format!("Root range end: {e}"))?;
        if self.sequence.root_motion.normalized_scale {
            from.scale = [1.; 3];
            to.scale = [1.; 3];
        }
        Ok(to.relative_to(from))
    }

    /// Evaluate one integer sample into reusable local track storage.
    fn keys(
        sequence: &UAnimSequence,
        slots: &[usize],
        bind: &[FTransform],
        out: &mut [FTransform],
        key: usize,
    ) -> Result<(), String> {
        for (track, &i) in sequence.tracks.iter().zip(slots) {
            out[i] = track
                .sample(key as f64, bind[i])
                .map_err(|e| format!("Sample key {key}: {e}"))?;
        }
        Ok(())
    }

    /// Cache neighboring keys and blend rotations in quaternion space at fractional times.
    pub fn evaluate(&mut self, frame: f64, pose: &mut FCSPose<'_>) -> Result<(), String> {
        self.evaluate_pose(frame, pose, false)
            .map_err(|e| format!("Sample animation: {e}"))
    }

    /// Sample the pose with the sequence's root lock policy after optional motion extraction.
    pub fn evaluate_pose(
        &mut self,
        frame: f64,
        pose: &mut FCSPose<'_>,
        extract: bool,
    ) -> Result<(), String> {
        if !frame.is_finite() {
            return Err("Invalid animation time".into());
        }
        let frame = frame.clamp(0., self.sequence.last_frame as f64);
        let key = frame.floor() as usize;
        if self.previous != Some(key) {
            let previous = self.previous.take();
            if previous.is_some_and(|n| n + 1 == key) {
                std::mem::swap(&mut self.from, &mut self.to)
            } else {
                Self::keys(&self.sequence, &self.slots, &self.bind, &mut self.from, key)
                    .map_err(|e| format!("Leading key: {e}"))?;
            }
            let next = (key + 1).min(self.sequence.last_frame);
            Self::keys(&self.sequence, &self.slots, &self.bind, &mut self.to, next)
                .map_err(|e| format!("Trailing key: {e}"))?;
            self.previous = Some(key);
        }
        let alpha = if self.sequence.step {
            frame.fract().round()
        } else {
            frame.fract()
        };
        let settings = self.sequence.root_motion;
        let lock = if settings.force_lock || (extract && settings.enabled) {
            Some(match settings.root_lock {
                ERootMotionRootLock::RefPose => self.bind[0],
                ERootMotionRootLock::Zero => FTransform::identity(),
                ERootMotionRootLock::AnimFirstFrame => self.first_root,
            })
        } else {
            None
        };
        pose.blend_with_root(&self.from, &self.to, alpha, lock)
            .map_err(|e| format!("Animation pose: {e}"))
    }
}
