use crate::reference_skeleton::{FReferenceSkeleton, FVirtualBone};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::collections::BTreeMap;
use ue_core::{archive::FArchive, transform::FTransform};

pub struct FReferencePose {
    pub pose_name: String,
    pub reference_pose: Vec<FTransform>,
    pub source_mesh_path_index: Option<usize>,
}

pub struct USkeleton {
    pub preview_mesh: Option<core_uobject::package::FSoftObjectPath>,
    pub name: String,
    pub reference_skeleton: FReferenceSkeleton,
    pub virtual_bones: Vec<FVirtualBone>,
    pub anim_retarget_sources: BTreeMap<String, FReferencePose>,
    pub guid: [u32; 4],
}

pub(crate) struct FSkinnedAssetArchive<'a> {
    pub name: String,
    pub properties: Vec<FPropertyTag<'a>>,
    pub data: FArchive<'a>,
}

impl<'a> FSkinnedAssetArchive<'a> {
    /// Open an editor asset at the boundary between tagged UObject data and native fields.
    pub fn open(bytes: &'a [u8], pkg: &FPackage, kind: &str) -> Result<Self, String> {
        if pkg.summary.ue5 < 1016 || pkg.summary.flags & 0x2000 != 0 {
            return Err(format!(
                "Unsupported {kind} serialization version {}",
                pkg.summary.ue5
            ));
        }
        let mut selected = None;
        for export in &pkg.exports {
            if export.outer == 0
                && export.asset
                && pkg
                    .object(export.class)
                    .map_err(|e| format!("Resolve {}: {e}", export.name))?
                    == kind
            {
                if selected.is_some() {
                    return Err(format!("Ambiguous {kind} package"));
                }
                selected = Some(export);
            }
        }
        let export = selected.ok_or_else(|| format!("No top-level {kind} asset"))?;
        let properties = FPropertyTag::read(bytes, pkg, export)
            .map_err(|e| format!("{} tags: {e}", export.name))?;
        let offset = |n| {
            export
                .offset
                .checked_add(n)
                .and_then(|x| usize::try_from(x).ok())
        };
        let start = offset(export.script.end).ok_or("Native start overflow")?;
        let end = offset(export.size).ok_or("Native end overflow")?;
        let mut data = FArchive::new(bytes.get(start..end).ok_or("Truncated native payload")?);
        if data
            .boolean()
            .map_err(|e| format!("Object GUID flag: {e}"))?
        {
            data.guid().map_err(|e| format!("Object GUID: {e}"))?;
        }
        Ok(Self {
            name: export.name.clone(),
            properties,
            data,
        })
    }
}

impl USkeleton {
    /// Decode the optional mesh assigned by Persona on an animation or its skeleton.
    pub(crate) fn preview_mesh(
        bytes: &[u8],
        pkg: &FPackage,
        tags: &[FPropertyTag<'_>],
    ) -> Result<Option<core_uobject::package::FSoftObjectPath>, String> {
        let Some(tag) = tags.iter().find(|f| f.name == "PreviewSkeletalMesh") else {
            return Ok(None);
        };
        let index = i32::from_le_bytes(
            tag.data
                .try_into()
                .map_err(|e| format!("Preview mesh index: {e}"))?,
        );
        pkg.soft_object_path(bytes, index)
            .map_err(|e| format!("PreviewSkeletalMesh: {e}"))
    }

    /// Load reference bones, virtual constraints and named retarget poses from an editor package.
    pub fn read(bytes: &[u8], pkg: &FPackage) -> Result<Self, String> {
        let FSkinnedAssetArchive {
            name,
            properties,
            mut data,
        } = FSkinnedAssetArchive::open(bytes, pkg, "Skeleton")
            .map_err(|e| format!("Skeleton export: {e}"))?;
        let mut reference_skeleton = FReferenceSkeleton::read(&mut data, pkg)
            .map_err(|e| format!("Skeleton {name}: {e}"))?;
        let virtual_bones = Self::virtual_links(&properties, pkg)
            .map_err(|e| format!("Virtual bones of {name}: {e}"))?;
        reference_skeleton
            .rebuild_ref_skeleton(&virtual_bones)
            .map_err(|e| format!("Expand {name}: {e}"))?;
        let count = data
            .count("retarget sources")
            .map_err(|e| format!("Pose sources: {e}"))?;
        let mut anim_retarget_sources = BTreeMap::new();
        for i in 0..count {
            let key = pkg
                .names
                .resolve(&mut data)
                .map_err(|e| format!("Retarget key {i}: {e}"))?;
            let pose_name = pkg
                .names
                .resolve(&mut data)
                .map_err(|e| format!("Pose name {i}: {e}"))?;
            let reference_pose =
                FReferenceSkeleton::read_pose(&mut data, reference_skeleton.raw_count())
                    .map_err(|e| format!("Retarget {key}: {e}"))?;
            let source_mesh_path_index = if pkg.summary.flags & 0x80000000 == 0 {
                Some(
                    data.count("soft object path")
                        .map_err(|e| format!("Source mesh {key}: {e}"))?,
                )
            } else {
                None
            };
            let pose = FReferencePose {
                pose_name,
                reference_pose,
                source_mesh_path_index,
            };
            if anim_retarget_sources
                .insert(key.to_lowercase(), pose)
                .is_some()
            {
                return Err(format!("Duplicate retarget source {key}"));
            }
        }
        let guid = data.guid().map_err(|e| format!("Skeleton GUID: {e}"))?;
        Ok(Self {
            preview_mesh: Self::preview_mesh(bytes, pkg, &properties)
                .map_err(|e| format!("Skeleton {name}: {e}"))?,
            name,
            reference_skeleton,
            virtual_bones,
            anim_retarget_sources,
            guid,
        })
    }

    /// Resolve virtual-bone names from the reflected struct array.
    fn virtual_links(
        tags: &[FPropertyTag<'_>],
        pkg: &FPackage,
    ) -> Result<Vec<FVirtualBone>, String> {
        let Some(tag) = tags.iter().find(|t| t.name == "VirtualBones") else {
            return Ok(Vec::new());
        };
        let rows = tag
            .structures(&pkg.names, pkg.summary.ue5, "VirtualBone")
            .map_err(|e| format!("Read links: {e}"))?;
        let mut links = Vec::with_capacity(rows.len());
        for row in rows {
            let field = |key: &str| {
                let tag = row
                    .iter()
                    .find(|t| t.name == key)
                    .ok_or_else(|| format!("Missing {key}"))?;
                pkg.names
                    .resolve(&mut FArchive::new(tag.data))
                    .map_err(|e| format!("Resolve {key}: {e}"))
            };
            links.push(FVirtualBone {
                source: field("SourceBoneName").map_err(|e| format!("Virtual source: {e}"))?,
                target: field("TargetBoneName").map_err(|e| format!("Virtual target: {e}"))?,
                name: field("VirtualBoneName").map_err(|e| format!("Virtual name: {e}"))?,
            });
        }
        Ok(links)
    }

    /// Select the reference pose or a named retarget source by comparison name.
    pub fn reference_pose(&self, source: Option<&str>) -> Result<&[FTransform], String> {
        match source {
            None => Ok(self.reference_skeleton.ref_bone_pose()),
            Some(key) => self
                .anim_retarget_sources
                .get(&key.to_lowercase())
                .map(|p| p.reference_pose.as_slice())
                .ok_or_else(|| format!("Unknown retarget source {key}")),
        }
    }
}
