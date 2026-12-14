use crate::{bone_pose::FCSPose, reference_skeleton::FReferenceSkeleton};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, transform::FTransform};

#[path = "AnimDataModel.rs"]
mod model;
pub use model::FBoneAnimationTrack;

pub struct UAnimSequence {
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
        Ok(FAnimSequenceInstance {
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
    pub sequence: UAnimSequence,
    slots: Vec<usize>,
    bind: Vec<FTransform>,
    from: Vec<FTransform>,
    to: Vec<FTransform>,
    previous: Option<usize>,
}

impl FAnimSequenceInstance {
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
        pose.blend(&self.from, &self.to, alpha)
            .map_err(|e| format!("Animation pose: {e}"))
    }
}
