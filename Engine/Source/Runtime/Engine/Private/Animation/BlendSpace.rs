use crate::{
    anim_sequence::{FAnimSequenceInstance, UAnimSequence},
    bone_pose::FCSPose,
    reference_skeleton::FReferenceSkeleton,
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, transform::FTransform};
#[path = "AimOffsetBlendSpace.rs"]
mod aim;
#[path = "BlendSpace1D.rs"]
mod line;
pub use aim::EAdditiveBasePoseType;
pub use line::FBlendSpace1D;
#[path = "BlendSpaceData.rs"]
mod data;
pub use data::{FBlendParameter, FBlendSpaceTriangle};

pub struct FBlendSample {
    pub input: [f64; 2],
    pub clip: usize,
    pub rate: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct FBlendSampleData {
    pub clip: usize,
    pub weight: f64,
    pub rate: f64,
}

pub struct UBlendSpace {
    pub is_aim_offset: bool,
    pub preview_base: Option<String>,
    pub line: Option<FBlendSpace1D>,
    pub name: String,
    pub skeleton: String,
    pub preview_mesh: Option<core_uobject::package::FSoftObjectPath>,
    pub clips: Vec<String>,
    pub samples: Vec<FBlendSample>,
    pub triangles: Vec<FBlendSpaceTriangle>,
    pub axes: [FBlendParameter; 2],
    pub interpolation_speed: f64,
    pub marker_sample: Option<usize>,
}

impl UBlendSpace {
    /// Resolve an imported animation or skeleton to the package mounted by the project.
    fn package(fields: &[FPropertyTag<'_>], pkg: &FPackage, key: &str) -> Result<String, String> {
        let reference = fields
            .iter()
            .find(|f| f.name == key)
            .ok_or_else(|| format!("Missing {key}"))?
            .object_index()
            .map_err(|e| format!("Reference {key}: {e}"))?;
        pkg.imported_package(reference)
            .map_err(|e| format!("Resolve {key}: {e}"))?
            .map(str::to_owned)
            .ok_or_else(|| format!("Unassigned {key}"))
    }

    /// Preserve every sample coordinate while sharing one sequence instance per distinct clip.
    fn sample(
        fields: &[FPropertyTag<'_>],
        pkg: &FPackage,
        clips: &mut Vec<String>,
    ) -> Result<FBlendSample, String> {
        let name =
            Self::package(fields, pkg, "Animation").map_err(|e| format!("Sample clip: {e}"))?;
        let clip = if let Some(i) = clips.iter().position(|s| s == &name) {
            i
        } else {
            clips.push(name);
            clips.len() - 1
        };
        let mut input = [0.; 2];
        let mut rate = 1.;
        for field in fields {
            match field.name.as_str() {
                "SampleValue" => {
                    let [x, y, _] = FArchive::new(field.data)
                        .doubles()
                        .map_err(|e| format!("Sample axes: {e}"))?;
                    if !x.is_finite() || !y.is_finite() {
                        return Err("Nonfinite sample input".into());
                    }
                    input = [x, y];
                }
                "RateScale" => {
                    rate = data::scalar(field).map_err(|e| format!("Sample speed: {e}"))?
                }
                _ => {}
            }
        }
        if rate == 0. {
            return Err("Stationary sample rate".into());
        }
        Ok(FBlendSample { input, clip, rate })
    }

    /// Decode the two-dimensional triangulated editor format and its animation references.
    pub fn read(bytes: &[u8], pkg: &FPackage) -> Result<Self, String> {
        let asset = pkg
            .exports
            .iter()
            .find(|e| e.asset && e.outer == 0)
            .ok_or("Missing BlendSpace export")?;
        let class = pkg
            .object(asset.class)
            .map_err(|e| format!("Blend class: {e}"))?;
        let is_aim_offset = match class {
            "BlendSpace" | "BlendSpace1D" => false,
            "AimOffsetBlendSpace" | "AimOffsetBlendSpace1D" => true,
            _ => return Err(format!("Unsupported blend class {class}")),
        };
        let fields =
            FPropertyTag::read(bytes, pkg, asset).map_err(|e| format!("Blend properties: {e}"))?;
        let skeleton =
            Self::package(&fields, pkg, "Skeleton").map_err(|e| format!("Blend skeleton: {e}"))?;
        let preview_mesh = crate::skeleton::USkeleton::preview_mesh(bytes, pkg, &fields)
            .map_err(|e| format!("Blend preview: {e}"))?;
        let dimension = FBlendSpace1D::dimension(&fields)
            .map_err(|e| format!("Dimension indices: {e}"))?
            .or_else(|| class.ends_with("1D").then_some(0));
        let preview_base = if fields.iter().any(|f| f.name == "PreviewBasePose") {
            Some(
                Self::package(&fields, pkg, "PreviewBasePose")
                    .map_err(|e| format!("Preview animation: {e}"))?,
            )
        } else {
            None
        };
        let mut axes = [None, None];
        let mut samples = Vec::new();
        let mut clips = Vec::new();
        let mut interpolation_speed = 0.;
        let mut topology = None;
        let mut marker_sample = None;
        for tag in &fields {
            match tag.name.as_str() {
                "BlendParameters" if tag.index < 2 => {
                    axes[tag.index] = Some(
                        FBlendParameter::read(tag, pkg)
                            .map_err(|e| format!("Axis {}: {e}", tag.index))?,
                    )
                }
                "TargetWeightInterpolationSpeedPerSec" => {
                    interpolation_speed =
                        data::scalar(tag).map_err(|e| format!("Target weight speed: {e}"))?
                }
                "bInterpolateUsingGrid" if tag.flags & 16 != 0 && dimension.is_none() => {
                    return Err("Grid interpolation requires grid samples".into());
                }
                "SampleData" => {
                    let rows = tag
                        .structures(&pkg.names, pkg.summary.ue5, "BlendSample")
                        .map_err(|e| format!("Sample array: {e}"))?;
                    for (i, row) in rows.iter().enumerate() {
                        samples.push(
                            Self::sample(row, pkg, &mut clips)
                                .map_err(|e| format!("Sample {i}: {e}"))?,
                        );
                    }
                }
                "SampleIndexWithMarkers" => {
                    let index = FArchive::new(tag.data)
                        .i32("marker sample")
                        .map_err(|e| format!("Marker index: {e}"))?;
                    marker_sample = usize::try_from(index).ok();
                }
                "BlendSpaceData" => topology = Some(tag.data),
                _ => {}
            }
        }
        if let Some(axis) = dimension {
            axes[1 - axis].get_or_insert_with(|| FBlendParameter {
                name: String::new(),
                min: 0.,
                max: 1.,
                divisions: 1,
                wrap: false,
            });
        }
        let [x, y] = axes;
        let axes = [
            x.ok_or("Missing horizontal blend parameter")?,
            y.ok_or("Missing vertical blend parameter")?,
        ];
        let line = dimension
            .map(|axis| {
                FBlendSpace1D::read(&fields, pkg, axis, samples.len(), axes[axis].divisions)
            })
            .transpose()
            .map_err(|e| format!("Linear blend: {e}"))?;
        let triangles = if line.is_some() {
            Vec::new()
        } else {
            let mut ar = FArchive::new(topology.ok_or("Missing blend topology")?);
            let tags = FPropertyTag::fields(&mut ar, &pkg.names, pkg.summary.ue5)
                .map_err(|e| format!("Blend topology: {e}"))?;
            let rows = tags
                .iter()
                .find(|f| f.name == "Triangles")
                .ok_or("Missing triangle list")?
                .structures(&pkg.names, pkg.summary.ue5, "BlendSpaceTriangle")
                .map_err(|e| format!("Triangle list: {e}"))?;
            let mut triangles = Vec::with_capacity(rows.len());
            for (i, row) in rows.iter().enumerate() {
                triangles.push(
                    FBlendSpaceTriangle::read(row, samples.len())
                        .map_err(|e| format!("Cell {i}: {e}"))?,
                );
            }
            if triangles.is_empty() {
                return Err("Empty triangulation".into());
            }
            triangles
        };
        let marker_sample = marker_sample.filter(|&i| i < samples.len());
        Ok(Self {
            name: asset.name.clone(),
            skeleton,
            preview_mesh,
            is_aim_offset,
            preview_base,
            line,
            clips,
            samples,
            axes,
            triangles,
            interpolation_speed,
            marker_sample,
        })
    }

    /// Validate each clip against the source skeleton and initialize the preview at zero input.
    pub fn bind(
        self,
        reference: &FReferenceSkeleton,
        mut load: impl FnMut(&str) -> Result<UAnimSequence, String>,
    ) -> Result<FBlendSpaceInstance, String> {
        let mut clips = Vec::with_capacity(self.clips.len());
        for name in &self.clips {
            let data = load(name).map_err(|e| format!("Read blend clip {name}: {e}"))?;
            if !data.skeleton.eq_ignore_ascii_case(&self.skeleton) {
                return Err(format!("Incompatible skeleton on {name}"));
            }
            clips.push(
                data.bind(reference)
                    .map_err(|e| format!("Bind blend clip {name}: {e}"))?,
            );
        }
        let aim = if self.is_aim_offset {
            Some(
                aim::FAimOffsetBlendSpace::bind(&self, &mut clips, reference, load)
                    .map_err(|e| format!("Aim offsets: {e}"))?,
            )
        } else {
            None
        };
        let mut result = FBlendSpaceInstance {
            aim,
            space: self,
            clips,
            cell: 0,
            input: [0.; 2],
            weights: Vec::new(),
            target: Vec::new(),
            accumulator: vec![FTransform::identity(); reference.raw_count()],
        };
        result
            .set_input([0.; 2], true)
            .map_err(|e| format!("Default blend: {e}"))?;
        Ok(result)
    }
}

pub struct FBlendSpaceInstance {
    aim: Option<aim::FAimOffsetBlendSpace>,
    pub space: UBlendSpace,
    clips: Vec<FAnimSequenceInstance>,
    cell: usize,
    input: [f64; 2],
    weights: Vec<FBlendSampleData>,
    target: Vec<FBlendSampleData>,
    accumulator: Vec<FTransform>,
}

impl FBlendSpaceInstance {
    /// Expose the current normalized input for the editor cursor.
    pub fn normalized_input(&self) -> [f64; 2] {
        std::array::from_fn(|i| self.space.axes[i].normalize(self.input[i]))
    }

    /// Return the contributions used in the most recent pose.
    pub fn weights(&self) -> &[FBlendSampleData] {
        &self.weights
    }

    /// Change parameters immediately for seeking or defer to the target weight interpolation.
    pub fn set_input(&mut self, input: [f64; 2], snap: bool) -> Result<(), String> {
        self.space
            .samples_from_blend_input(input, &mut self.cell, &mut self.target)
            .map_err(|e| format!("Blend input {input:?}: {e}"))?;
        self.input = input;
        if snap || self.space.interpolation_speed <= 0. {
            self.weights.clone_from(&self.target)
        }
        Ok(())
    }

    /// Move sample weights at the authored rate and normalize surviving contributions.
    pub fn update_weights(&mut self, seconds: f64) {
        let step = seconds.max(0.) * self.space.interpolation_speed;
        if step <= 0. {
            return;
        }
        for t in &self.target {
            if !self.weights.iter().any(|w| w.clip == t.clip) {
                self.weights.push(FBlendSampleData { weight: 0., ..*t })
            }
        }
        for entry in &mut self.weights {
            let target = self.target.iter().find(|v| v.clip == entry.clip);
            let goal = target.map_or(0., |v| v.weight);
            if let Some(t) = target {
                entry.rate = t.rate
            }
            entry.weight += (goal - entry.weight).clamp(-step, step);
        }
        self.weights.retain(|v| v.weight > 1e-5);
        let total = self.weights.iter().map(|v| v.weight).sum::<f64>();
        if total <= 0. {
            self.weights.clone_from(&self.target);
            return;
        }
        for v in &mut self.weights {
            v.weight /= total
        }
        self.weights.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    }

    /// Calculate the effective cycle duration in seconds for normalized playback.
    pub fn duration(&self) -> f64 {
        if let Some((_, length)) = self.aim.as_ref().and_then(|aim| aim.timeline()) {
            return length;
        }
        self.weights
            .iter()
            .map(|entry| self.clips[entry.clip].sequence.length * entry.weight / entry.rate.abs())
            .sum()
    }

    /// Determine the highest source key count for frame stepping the normalized cycle.
    pub fn last_frame(&self) -> usize {
        if let Some((frames, _)) = self.aim.as_ref().and_then(|aim| aim.timeline()) {
            return frames;
        }
        self.clips
            .iter()
            .map(|c| c.sequence.last_frame)
            .max()
            .unwrap_or_default()
    }

    /// Select the strongest sample with authored sync markers, independent of idle weight.
    pub fn marker_leader(&self) -> Option<usize> {
        self.space.marker_sample?;
        self.weights
            .iter()
            .find(|sample| {
                !self.clips[sample.clip]
                    .sequence
                    .marker_data
                    .markers
                    .is_empty()
            })
            .map(|entry| entry.clip)
    }

    /// Map the common clock onto the follower's authored marker interval.
    fn phase_for(&self, leader: Option<usize>, sample: &FBlendSampleData, phase: f64) -> f64 {
        let normalized = if sample.rate < 0. { 1. - phase } else { phase };
        let Some(id) = leader.filter(|&i| i != sample.clip) else {
            return normalized;
        };
        let source = &self.clips[id].sequence;
        let target = &self.clips[sample.clip].sequence;
        target
            .marker_data
            .follow(
                target.length,
                &source.marker_data,
                source.length,
                normalized,
            )
            .unwrap_or(normalized)
    }

    /// Inspect the sampled marker interval without retaining per-frame references in the player.
    pub fn marker_position(
        &self,
        index: usize,
        phase: f64,
    ) -> Option<crate::anim_sync::FMarkerSyncAnimPosition<'_>> {
        let entry = self.weights.get(index)?;
        let time = self.phase_for(self.marker_leader(), entry, phase);
        let clip = &self.clips[entry.clip].sequence;
        clip.marker_data.position(time, clip.length)
    }

    /// Blend the active local poses with hemisphere-corrected quaternion accumulation.
    pub fn evaluate(&mut self, phase: f64, pose: &mut FCSPose<'_>) -> Result<(), String> {
        if self.accumulator.len() != pose.local_mut().len() || self.weights.is_empty() {
            return Err("Invalid blend pose storage".into());
        }
        let leader = self.marker_leader();
        for (index, sample) in self.weights.iter().enumerate() {
            let position = self.phase_for(leader, sample, phase);
            if let Some(aim) = &mut self.aim {
                aim.prepare(sample.clip, position, pose)
                    .map_err(|e| format!("Aim source: {e}"))?
            }
            let clip = &mut self.clips[sample.clip];
            clip.evaluate_pose(position * clip.sequence.last_frame as f64, pose, true)
                .map_err(|e| format!("Sample {}: {e}", clip.sequence.name))?;
            if let Some(aim) = &self.aim {
                aim.convert(sample.clip, pose)
            } else if self.weights.len() == 1 {
                return Ok(());
            }
            for (out, src) in self.accumulator.iter_mut().zip(pose.local()) {
                let weight = sample.weight;
                let previous = if index == 0 { 0. } else { 1. };
                let dot = out
                    .rotation
                    .0
                    .iter()
                    .zip(src.rotation.0)
                    .map(|(x, y)| x * y)
                    .sum::<f64>();
                let signed = if index > 0 && dot < 0. {
                    -weight
                } else {
                    weight
                };
                for i in 0..4 {
                    out.rotation.0[i] = previous * out.rotation.0[i] + src.rotation.0[i] * signed
                }
                for i in 0..3 {
                    out.translation[i] =
                        previous * out.translation[i] + src.translation[i] * weight;
                    out.scale[i] = previous * out.scale[i] + src.scale[i] * weight;
                }
            }
        }
        for bone in &mut self.accumulator {
            let norm = bone.rotation.0.iter().map(|x| x * x).sum::<f64>().sqrt();
            if norm <= f64::EPSILON || !norm.is_finite() {
                return Err("Invalid blended orientation".into());
            }
            for x in &mut bone.rotation.0 {
                *x /= norm
            }
        }
        if let Some(aim) = &mut self.aim {
            return aim
                .apply(phase, &self.accumulator, pose)
                .map_err(|e| format!("Compose aim: {e}"));
        }
        pose.set_pose(&self.accumulator)
            .map_err(|e| format!("Apply blend: {e}"))
    }
}
