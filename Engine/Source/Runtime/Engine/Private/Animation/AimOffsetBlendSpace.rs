use crate::{
    anim_sequence::{FAnimSequenceInstance, UAnimSequence},
    bone_pose::FCSPose,
    reference_skeleton::FReferenceSkeleton,
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, transform::FTransform};

pub enum EAdditiveBasePoseType {
    RefPose,
    AnimFrame(String, i32),
    LocalAnimFrame(i32),
    AnimScaled(String),
}

impl EAdditiveBasePoseType {
    /// Decode the base source only for mesh-space rotation offset sequences.
    pub(crate) fn read(pkg: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Option<Self>, String> {
        let mode = |key: &str| -> Result<Option<String>, String> {
            let Some(tag) = tags.iter().find(|t| t.name == key) else {
                return Ok(None);
            };
            let name = pkg
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("Read {key}: {e}"))?;
            Ok(Some(name.rsplit("::").next().unwrap_or(&name).to_owned()))
        };
        if mode("AdditiveAnimType")
            .map_err(|e| format!("Additive type: {e}"))?
            .as_deref()
            != Some("AAT_RotationOffsetMeshSpace")
        {
            return Ok(None);
        }
        let mut frame = 0;
        if let Some(field) = tags.iter().find(|t| t.name == "RefFrameIndex") {
            frame = FArchive::new(field.data)
                .i32("base frame")
                .map_err(|e| format!("Reference frame: {e}"))?;
        }
        let source = || -> Result<String, String> {
            let id = tags
                .iter()
                .find(|t| t.name == "RefPoseSeq")
                .ok_or("Missing additive base")?
                .object_index()
                .map_err(|e| format!("Base reference: {e}"))?;
            pkg.imported_package(id)
                .map_err(|e| format!("Resolve additive base: {e}"))?
                .map(str::to_owned)
                .ok_or_else(|| "No base animation package".into())
        };
        let value = match mode("RefPoseType")
            .map_err(|e| format!("Additive base type: {e}"))?
            .as_deref()
        {
            None | Some("ABPT_RefPose") => Self::RefPose,
            Some("ABPT_AnimFrame") => {
                Self::AnimFrame(source().map_err(|e| format!("Fixed base: {e}"))?, frame)
            }
            Some("ABPT_LocalAnimFrame") => Self::LocalAnimFrame(frame),
            Some("ABPT_AnimScaled") => {
                Self::AnimScaled(source().map_err(|e| format!("Scaled base: {e}"))?)
            }
            Some(value) => return Err(format!("Unknown additive base {value}")),
        };
        Ok(Some(value))
    }
}

struct FBasePose {
    values: Vec<FTransform>,
    scaled: Option<usize>,
}

pub struct FAimOffsetBlendSpace {
    animations: Vec<FAnimSequenceInstance>,
    bases: Vec<FBasePose>,
    preview: Option<usize>,
    parents: Vec<Option<usize>>,
    reference: Vec<FTransform>,
}

impl FAimOffsetBlendSpace {
    /// Use the preview source timebase for offset samples authored as single keys.
    pub(super) fn timeline(&self) -> Option<(usize, f64)> {
        let clip = &self.animations[self.preview?].sequence;
        Some((clip.last_frame, clip.length))
    }

    /// Load each distinct referenced base once, including the editor preview animation.
    pub(super) fn bind(
        space: &super::UBlendSpace,
        clips: &mut [FAnimSequenceInstance],
        reference: &FReferenceSkeleton,
        mut load: impl FnMut(&str) -> Result<UAnimSequence, String>,
    ) -> Result<Self, String> {
        let mut names = Vec::<String>::new();
        let mut animations = Vec::new();
        let mut resolve = |path: &str| -> Result<usize, String> {
            if let Some(index) = names.iter().position(|p| p.eq_ignore_ascii_case(path)) {
                return Ok(index);
            }
            let data = load(path).map_err(|e| format!("Read base {path}: {e}"))?;
            if !data.skeleton.eq_ignore_ascii_case(&space.skeleton) {
                return Err(format!("Incompatible base skeleton on {path}"));
            }
            names.push(path.to_owned());
            animations.push(
                data.bind(reference)
                    .map_err(|e| format!("Bind base {path}: {e}"))?,
            );
            Ok(animations.len() - 1)
        };
        let preview = space
            .preview_base
            .as_deref()
            .map(&mut resolve)
            .transpose()
            .map_err(|e| format!("Preview base: {e}"))?;
        let mut indices = Vec::with_capacity(clips.len());
        for clip in &*clips {
            let id = match &clip.sequence.mesh_space_base {
                Some(
                    EAdditiveBasePoseType::AnimFrame(path, _)
                    | EAdditiveBasePoseType::AnimScaled(path),
                ) => Some(resolve(path).map_err(|e| format!("Sample reference: {e}"))?),
                Some(_) => None,
                None => {
                    return Err(format!(
                        "{} has no mesh rotation offsets",
                        clip.sequence.name
                    ));
                }
            };
            indices.push(id);
        }
        let count = reference.raw_count();
        let parents = reference.bones()[..count]
            .iter()
            .map(|v| v.parent_index)
            .collect();
        let mut bases = Vec::with_capacity(clips.len());
        for (clip, id) in clips.iter_mut().zip(indices) {
            let mut pose = FCSPose::new(reference);
            let mut scaled = None;
            match (&clip.sequence.mesh_space_base, id) {
                (Some(EAdditiveBasePoseType::AnimFrame(_, frame)), Some(i)) => animations[i]
                    .evaluate(f64::from(*frame), &mut pose)
                    .map_err(|e| format!("Fixed reference key: {e}"))?,
                (Some(EAdditiveBasePoseType::LocalAnimFrame(frame)), _) => clip
                    .evaluate(f64::from(*frame), &mut pose)
                    .map_err(|e| format!("Local reference key: {e}"))?,
                (Some(EAdditiveBasePoseType::AnimScaled(_)), Some(i)) => scaled = Some(i),
                (Some(EAdditiveBasePoseType::RefPose), _) => {}
                _ => return Err(format!("Missing additive base for {}", clip.sequence.name)),
            }
            let mut values = pose.local()[..count].to_vec();
            Self::capture(&mut values, &pose);
            bases.push(FBasePose { values, scaled });
        }
        Ok(Self {
            animations,
            bases,
            preview,
            parents,
            reference: reference.ref_bone_pose()[..count].to_vec(),
        })
    }

    /// Cache mesh-space orientations together with local translations and scales.
    fn capture(out: &mut [FTransform], pose: &FCSPose<'_>) {
        for ((item, local), component) in out.iter_mut().zip(pose.local()).zip(pose.component()) {
            *item = *local;
            item.rotation = component.rotation;
        }
    }

    /// Sample time-dependent reference clips before evaluating their target tracks.
    pub(super) fn prepare(
        &mut self,
        index: usize,
        phase: f64,
        pose: &mut FCSPose<'_>,
    ) -> Result<(), String> {
        let base = &mut self.bases[index];
        if let Some(id) = base.scaled {
            let clip = &mut self.animations[id];
            clip.evaluate(phase * clip.sequence.last_frame as f64, pose)
                .map_err(|e| format!("Scaled reference: {e}"))?;
            Self::capture(&mut base.values, pose);
        }
        Ok(())
    }

    /// Convert an absolute authored track to additive deltas before weighted accumulation.
    pub(super) fn convert(&self, index: usize, pose: &mut FCSPose<'_>) {
        for (bone, base) in self.bases[index].values.iter().enumerate() {
            let rotation = pose.component()[bone]
                .rotation
                .compose(base.rotation.inverse());
            let local = &mut pose.local_mut()[bone];
            local.rotation = rotation;
            for i in 0..3 {
                local.translation[i] -= base.translation[i];
                let scale = base.scale[i];
                local.scale[i] = if scale.abs() > 1e-8 {
                    local.scale[i] / scale - 1.
                } else {
                    -1.
                };
            }
        }
    }

    /// Apply rotation deltas in mesh space and reconstruct local rotations child first.
    pub(super) fn apply(
        &mut self,
        phase: f64,
        offsets: &[FTransform],
        pose: &mut FCSPose<'_>,
    ) -> Result<(), String> {
        if let Some(id) = self.preview {
            let clip = &mut self.animations[id];
            clip.evaluate_pose(phase * clip.sequence.last_frame as f64, pose, true)
                .map_err(|e| format!("Preview base pose: {e}"))?;
        } else {
            pose.set_pose(&self.reference)
                .map_err(|e| format!("Bind base pose: {e}"))?
        }
        for (bone, delta) in offsets.iter().enumerate() {
            let rotation = delta.rotation.compose(pose.component()[bone].rotation);
            let local = &mut pose.local_mut()[bone];
            local.rotation = rotation;
            for i in 0..3 {
                local.translation[i] += delta.translation[i];
                local.scale[i] *= 1. + delta.scale[i];
            }
        }
        let local = pose.local_mut();
        for (i, parent) in self.parents.iter().enumerate().rev() {
            if let Some(p) = parent {
                local[i].rotation = local[*p].rotation.inverse().compose(local[i].rotation)
            }
        }
        pose.update_component_space();
        Ok(())
    }
}
