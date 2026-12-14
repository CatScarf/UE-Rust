use core_uobject::package::FPackage;
use std::collections::BTreeMap;
use ue_core::{archive::FArchive, transform::FTransform};

#[derive(Clone, Debug)]
pub struct FMeshBoneInfo {
    pub name: String,
    pub parent_index: Option<usize>,
    pub export_name: String,
}

#[derive(Debug)]
pub struct FVirtualBone {
    pub source: String,
    pub target: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug)]
pub struct FVirtualBoneRefData {
    pub bone: usize,
    pub source: usize,
    pub target: usize,
}

pub struct FReferenceSkeleton {
    bones: Vec<FMeshBoneInfo>,
    pose: Vec<FTransform>,
    name_to_index: BTreeMap<String, usize>,
    raw_count: usize,
    virtuals: Vec<FVirtualBoneRefData>,
}

impl FMeshBoneInfo {
    /// Read one parent-first bone record from an editor or filtered package.
    fn read(ar: &mut FArchive<'_>, package: &FPackage) -> Result<Self, String> {
        let name = package
            .names
            .resolve(ar)
            .map_err(|e| format!("Bone name: {e}"))?;
        let parent = ar
            .i32("parent index")
            .map_err(|e| format!("Parent of {name}: {e}"))?;
        let parent_index = if parent == -1 {
            None
        } else {
            Some(usize::try_from(parent).map_err(|e| format!("Parent {parent} of {name}: {e}"))?)
        };
        let export_name = if package.summary.flags & 0x80000000 == 0 {
            ar.string()
                .map_err(|e| format!("Export name of {name}: {e}"))?
        } else {
            name.clone()
        };
        Ok(Self {
            name,
            parent_index,
            export_name,
        })
    }
}

impl FReferenceSkeleton {
    /// Read the shared native skeleton payload and verify its serialized reverse index.
    pub fn read(ar: &mut FArchive<'_>, package: &FPackage) -> Result<Self, String> {
        let count = ar
            .count("reference bones")
            .map_err(|e| format!("Bone table: {e}"))?;
        if count > u16::MAX as usize {
            return Err(format!("Too many reference bones: {count}"));
        }
        let mut bones = Vec::with_capacity(count);
        for i in 0..count {
            bones
                .push(FMeshBoneInfo::read(ar, package).map_err(|e| format!("Read bone {i}: {e}"))?);
        }
        let pose = Self::read_pose(ar, count).map_err(|e| format!("Reference transforms: {e}"))?;
        let skeleton = Self::new(bones, pose).map_err(|e| format!("Reference hierarchy: {e}"))?;
        let entries = ar
            .count("bone map")
            .map_err(|e| format!("Name index: {e}"))?;
        if entries != count {
            return Err(format!("{entries} name entries for {count} bones"));
        }
        let mut seen = vec![false; count];
        for i in 0..entries {
            let name = package
                .names
                .resolve(ar)
                .map_err(|e| format!("Bone map entry {i}: {e}"))?;
            let index = ar
                .count("bone index")
                .map_err(|e| format!("Index of {name}: {e}"))?;
            if skeleton.find_bone_index(&name) != Some(index)
                || std::mem::replace(&mut seen[index], true)
            {
                return Err(format!("Inconsistent bone map {name} -> {index}"));
            }
        }
        Ok(skeleton)
    }

    /// Decode a transform array with an exact bone count.
    pub(super) fn read_pose(
        ar: &mut FArchive<'_>,
        expected: usize,
    ) -> Result<Vec<FTransform>, String> {
        let count = ar
            .count("pose transforms")
            .map_err(|e| format!("Pose size: {e}"))?;
        if count != expected {
            return Err(format!("Expected {expected} transforms, found {count}"));
        }
        (0..count)
            .map(|i| FTransform::read(ar).map_err(|e| format!("Bone transform {i}: {e}")))
            .collect()
    }

    /// Establish parent order and unique comparison names before exposing a pose.
    pub fn new(bones: Vec<FMeshBoneInfo>, pose: Vec<FTransform>) -> Result<Self, String> {
        let raw_count = bones.len();
        if raw_count != pose.len() {
            return Err(format!("{raw_count} bones with {} transforms", pose.len()));
        }
        let mut name_to_index = BTreeMap::new();
        for (i, bone) in bones.iter().enumerate() {
            if !matches!((i, bone.parent_index), (0, None))
                && !bone.parent_index.is_some_and(|p| p < i)
            {
                return Err(format!(
                    "Invalid parent {:?} for bone {i} {}",
                    bone.parent_index, bone.name
                ));
            }
            if bone.name.is_empty()
                || bone.name.eq_ignore_ascii_case("None")
                || name_to_index.insert(bone.name.to_lowercase(), i).is_some()
            {
                return Err(format!("Invalid or duplicate bone {}", bone.name));
            }
        }
        Ok(Self {
            bones,
            pose,
            name_to_index,
            raw_count,
            virtuals: Vec::new(),
        })
    }

    /// Resolve a bone using its case-insensitive comparison spelling.
    pub fn find_bone_index(&self, name: &str) -> Option<usize> {
        self.name_to_index.get(&name.to_lowercase()).copied()
    }

    /// Return the original number of imported bones before virtual expansion.
    pub fn raw_count(&self) -> usize {
        self.raw_count
    }

    /// Return parent-first bone metadata including resolved virtual bones.
    pub fn bones(&self) -> &[FMeshBoneInfo] {
        &self.bones
    }

    /// Borrow local-space reference transforms in bone order.
    pub fn ref_bone_pose(&self) -> &[FTransform] {
        &self.pose
    }

    /// Borrow the resolved source and target slots used during pose evaluation.
    pub fn virtual_bones(&self) -> &[FVirtualBoneRefData] {
        &self.virtuals
    }

    /// Resolve a descendant chain back to a possible ancestor.
    pub fn depth_between(&self, mut child: usize, ancestor: usize) -> Option<usize> {
        self.bones.get(child)?;
        let mut depth = 0;
        while child != ancestor {
            child = self.bones[child].parent_index?;
            depth += 1;
        }
        Some(depth)
    }

    /// Expand an arbitrary bone selection into a parent-first compact pose.
    pub fn ensure_parents_exist(&self, required: &[usize]) -> Result<Vec<usize>, String> {
        let mut keep = vec![false; self.bones.len()];
        for &i in required {
            *keep
                .get_mut(i)
                .ok_or_else(|| format!("Invalid required bone {i}"))? = true;
        }
        for v in self.virtuals.iter().rev() {
            if keep[v.bone] {
                keep[v.source] = true;
                keep[v.target] = true
            }
        }
        for i in (0..keep.len()).rev() {
            if keep[i]
                && let Some(p) = self.bones[i].parent_index
            {
                keep[p] = true
            }
        }
        Ok(keep
            .into_iter()
            .enumerate()
            .filter_map(|(i, used)| used.then_some(i))
            .collect())
    }

    /// Resolve virtual links against this mesh, skipping targets absent from reduced skeletons.
    pub fn rebuild_ref_skeleton(&mut self, virtuals: &[FVirtualBone]) -> Result<(), String> {
        self.bones.truncate(self.raw_count);
        self.pose.truncate(self.raw_count);
        self.name_to_index
            .retain(|_, index| *index < self.raw_count);
        self.virtuals.clear();
        if virtuals.is_empty() {
            return Ok(());
        }
        let mut component = Vec::<FTransform>::with_capacity(self.raw_count);
        for (bone, &local) in self.bones.iter().zip(&self.pose) {
            component.push(
                bone.parent_index
                    .map_or(local, |p| component[p].child(local, [false; 3])),
            );
        }
        for link in virtuals {
            let (Some(source), Some(target)) = (
                self.find_bone_index(&link.source),
                self.find_bone_index(&link.target),
            ) else {
                continue;
            };
            let bone = self.bones.len();
            let key = link.name.to_lowercase();
            if key.is_empty() || self.name_to_index.contains_key(&key) {
                return Err(format!("Duplicate virtual bone {}", link.name));
            }
            self.name_to_index.insert(key, bone);
            self.bones.push(FMeshBoneInfo {
                name: link.name.clone(),
                parent_index: Some(source),
                export_name: link.name.clone(),
            });
            self.pose
                .push(component[target].relative_to(component[source]));
            component.push(component[target]);
            self.virtuals.push(FVirtualBoneRefData {
                bone,
                source,
                target,
            });
        }
        Ok(())
    }
}
