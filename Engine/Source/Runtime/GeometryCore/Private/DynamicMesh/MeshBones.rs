use crate::dynamic_bone_attribute::{
    FDynamicMeshBoneNameAttribute, FDynamicMeshBoneParentIndexAttribute,
    FDynamicMeshBonePoseAttribute, FMeshBoneTransform,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Skeleton bone attribute bundle associated with a dynamic mesh.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMeshBoneAttributes {
    pub names: FDynamicMeshBoneNameAttribute,
    pub parent_indices: FDynamicMeshBoneParentIndexAttribute,
    pub poses: FDynamicMeshBonePoseAttribute,
}

impl FMeshBoneAttributes {
    /// Return the number of bones stored in this skeleton.
    pub fn num_bones(&self) -> usize {
        self.names.num()
    }

    /// Return true when two bone attribute bundles have identical names, parents, and poses.
    pub fn is_same_as(&self, other: &Self) -> bool {
        self.names.is_same_as(&other.names)
            && self.parent_indices.is_same_as(&other.parent_indices)
            && self.poses.is_same_transforms(&other.poses)
    }
}

/// Ordered skeleton hierarchy returned by FMeshBones utilities.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FOrderedMeshBones {
    pub bone_names: Vec<String>,
    pub bone_parent_idx: Vec<i32>,
    pub bone_pose: Vec<FMeshBoneTransform>,
    pub order_changed: bool,
}

/// Bone hierarchy query and topological sorting utilities matching UE 6 FMeshBones.
pub struct FMeshBones;

impl FMeshBones {
    /// Collect direct (or recursive BFS) child bone indices under `bone_index`.
    pub fn get_bone_children(
        bones: &FMeshBoneAttributes,
        bone_index: i32,
        recursive: bool,
    ) -> Vec<i32> {
        let parents = &bones.parent_indices.attrib_values;
        let mut children = Vec::new();
        for (idx, &p) in parents.iter().enumerate() {
            if p == bone_index {
                children.push(idx as i32);
            }
        }
        if !recursive {
            return children;
        }
        let mut children_map: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
        for (idx, &p) in parents.iter().enumerate() {
            children_map.entry(p).or_default().push(idx as i32);
        }
        let mut bfs: VecDeque<i32> = children.iter().copied().collect();
        while let Some(child_idx) = bfs.pop_front() {
            if let Some(grand_children) = children_map.get(&child_idx) {
                for &gc in grand_children {
                    bfs.push_back(gc);
                    children.push(gc);
                }
            }
        }
        children
    }

    /// Return skeleton arrays sorted so every child index strictly exceeds its parent index (root at 0).
    pub fn get_bones_in_increasing_order(bones: &FMeshBoneAttributes) -> Option<FOrderedMeshBones> {
        let names = &bones.names.attrib_values;
        let parents = &bones.parent_indices.attrib_values;
        let poses = &bones.poses.attrib_values;
        let n = names.len();
        if n == 0 {
            return Some(FOrderedMeshBones::default());
        }
        if parents.len() != n || poses.len() != n {
            return None;
        }
        let mut is_increasing = true;
        for (idx, &parent) in parents.iter().enumerate() {
            if (parent < 0 && idx != 0) || (idx as i32) <= parent {
                is_increasing = false;
                break;
            }
        }
        if is_increasing {
            return Some(FOrderedMeshBones {
                bone_names: names.clone(),
                bone_parent_idx: parents.clone(),
                bone_pose: poses.clone(),
                order_changed: false,
            });
        }
        let root_idx = parents.iter().position(|&p| p < 0)? as i32;
        let children = Self::get_bone_children(bones, root_idx, true);
        let mut name_to_index = BTreeMap::new();
        let mut out_names = Vec::with_capacity(n);
        let mut out_parents = Vec::with_capacity(n);
        let mut out_poses = Vec::with_capacity(n);

        name_to_index.insert(names[root_idx as usize].clone(), 0i32);
        out_names.push(names[root_idx as usize].clone());
        out_parents.push(-1);
        out_poses.push(poses[root_idx as usize]);

        for &bidx in &children {
            let new_idx = out_names.len() as i32;
            name_to_index.insert(names[bidx as usize].clone(), new_idx);
            out_names.push(names[bidx as usize].clone());
            out_poses.push(poses[bidx as usize]);
        }
        for &bidx in &children {
            let old_parent = parents[bidx as usize];
            let new_parent = if old_parent < 0 {
                -1
            } else {
                name_to_index
                    .get(&names[old_parent as usize])
                    .copied()
                    .unwrap_or(-1)
            };
            out_parents.push(new_parent);
        }
        Some(FOrderedMeshBones {
            bone_names: out_names,
            bone_parent_idx: out_parents,
            bone_pose: out_poses,
            order_changed: true,
        })
    }

    /// Combine bone skeletons across multiple LOD meshes into a single ordered reference skeleton.
    pub fn combine_lod_bones_to_reference_skeleton(
        lods: &[FMeshBoneAttributes],
    ) -> Option<FOrderedMeshBones> {
        if lods.is_empty() {
            return Some(FOrderedMeshBones::default());
        }
        let all_same = lods.iter().skip(1).all(|b| lods[0].is_same_as(b));
        if all_same {
            return Self::get_bones_in_increasing_order(&lods[0]);
        }
        let (max_lod_idx, _) = lods.iter().enumerate().max_by_key(|(_, b)| b.num_bones())?;
        let superset: BTreeSet<&str> = lods[max_lod_idx]
            .names
            .attrib_values
            .iter()
            .map(String::as_str)
            .collect();
        for (idx, lod) in lods.iter().enumerate() {
            if idx == max_lod_idx {
                continue;
            }
            for name in &lod.names.attrib_values {
                if !superset.contains(name.as_str()) {
                    return None;
                }
            }
        }
        let mut res = Self::get_bones_in_increasing_order(&lods[max_lod_idx])?;
        res.order_changed = true;
        Some(res)
    }
}
