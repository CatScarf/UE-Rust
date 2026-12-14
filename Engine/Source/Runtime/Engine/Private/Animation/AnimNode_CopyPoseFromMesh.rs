use super::FFields;
use crate::{
    bone_pose::{FCSPose, FSkeletonToMeshLinkup},
    reference_skeleton::FReferenceSkeleton,
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, transform::FTransform};

pub struct FAnimNodeCopyPoseFromMesh {
    link: FSkeletonToMeshLinkup,
    mesh_space: bool,
    parents: Vec<Option<usize>>,
    bind: Vec<FTransform>,
}

impl FAnimNodeCopyPoseFromMesh {
    /// Bind the attached-parent pose source reached by the generated class's root link.
    pub fn bind(
        bytes: &[u8],
        pkg: &FPackage,
        class: &str,
        source: &FReferenceSkeleton,
        target: &FReferenceSkeleton,
    ) -> Result<Self, String> {
        let name = format!("Default__{class}");
        let cdo = pkg
            .exports
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| format!("Missing {name}"))?;
        if pkg
            .object(cdo.class)
            .map_err(|e| format!("Copy class: {e}"))?
            != class
        {
            return Err(format!("Wrong class for {name}"));
        }
        let defaults =
            FPropertyTag::read(bytes, pkg, cdo).map_err(|e| format!("Pose defaults: {e}"))?;
        let nodes: Vec<_> = defaults
            .iter()
            .filter_map(|t| {
                t.types
                    .get(1)
                    .filter(|k| k.starts_with("AnimNode_"))
                    .map(|k| (k.as_str(), t))
            })
            .collect();
        let mut link = nodes
            .iter()
            .position(|(k, _)| *k == "AnimNode_Root")
            .ok_or("Copy graph lacks root")?;
        for _ in 0..nodes.len() {
            let &(kind, tag) = nodes
                .get(link)
                .ok_or_else(|| format!("Invalid pose node {link}"))?;
            let tags =
                FPropertyTag::fields(&mut FArchive::new(tag.data), &pkg.names, pkg.summary.ue5)
                    .map_err(|e| format!("Read {kind}: {e}"))?;
            let f = FFields { pkg, tags: &tags };
            match kind {
                "AnimNode_Root" | "AnimNode_ControlRig" | "AnimNode_Slot" => {
                    link = f.link().map_err(|e| format!("Source of {kind}: {e}"))?
                }
                "AnimNode_CopyPoseFromMesh" => {
                    return Self::from_parent(&f, source, target)
                        .map_err(|e| format!("Attached pose: {e}"));
                }
                _ => return Err(format!("Unsupported attached source {kind}")),
            }
        }
        Err("Circular pose links".into())
    }

    /// Resolve matching bones once and retain the source parents for local-space conversion.
    fn from_parent(
        fields: &FFields<'_, '_>,
        source: &FReferenceSkeleton,
        target: &FReferenceSkeleton,
    ) -> Result<Self, String> {
        if !fields
            .flag("bUseAttachedParent")
            .map_err(|e| format!("Parent flag: {e}"))?
            || fields
                .int("SourceMeshComponent")
                .map_err(|e| format!("Explicit source: {e}"))?
                != 0
            || fields
                .name("RootBoneToCopy")
                .map_err(|e| format!("Copy root: {e}"))?
                != "None"
        {
            return Err("Copy requires an attached parent and the full skeleton".into());
        }
        for name in ["bCopyCurves", "bCopyCustomAttributes"] {
            if fields
                .flag(name)
                .map_err(|e| format!("Copy setting: {e}"))?
            {
                return Err(format!("Unsupported {name}"));
            }
        }
        let mesh_space = fields
            .flag("bUseMeshPose")
            .map_err(|e| format!("Pose space: {e}"))?;
        let link = FSkeletonToMeshLinkup::build(source, target)
            .map_err(|e| format!("Bone mapping: {e}"))?;
        let parents = source.bones().iter().map(|b| b.parent_index).collect();
        Ok(Self {
            link,
            mesh_space,
            parents,
            bind: target.ref_bone_pose().to_vec(),
        })
    }

    /// Copy valid parent bones while restoring unmatched destination bones to the reference pose.
    pub fn evaluate(&self, source: &FCSPose<'_>, target: &mut FCSPose<'_>) -> Result<(), String> {
        if self.mesh_space {
            return self
                .link
                .transfer(source, target)
                .map_err(|e| format!("Mesh space copy: {e}"));
        }
        let transforms = source.component();
        if transforms.len() != self.parents.len() || target.local().len() != self.bind.len() {
            return Err("Changed pose copy hierarchy".into());
        }
        for (i, local) in target.local_mut().iter_mut().enumerate() {
            let Some(index) = self.link.skeleton_index(i) else {
                *local = self.bind[i];
                continue;
            };
            let value = transforms[index];
            *local = match self.parents[index] {
                Some(parent) if i != 0 => value.relative_to(transforms[parent]),
                _ => value,
            };
        }
        target.update_component_space();
        Ok(())
    }
}
