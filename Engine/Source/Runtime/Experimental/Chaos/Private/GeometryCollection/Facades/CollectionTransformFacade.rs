//! Hierarchical transform evaluation, reparenting, and cycle detection matching UE 6 `FCollectionTransformFacade`.

use std::collections::BTreeSet;
use ue_core::transform::{FQuat, FTransform, FVector};

use crate::pbd_rigids_evolution::collection_hierarchy_facade::{
    FCollectionHierarchyFacade, FTransformCollectionData, INDEX_NONE,
};

const SMALL_NUMBER: f64 = 1e-10;

/// Rotate a vector by unit quaternion `q`.
fn rotate_vec(q: FQuat, v: FVector) -> FVector {
    let [qx, qy, qz, qw] = q.0;
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

/// Invert a unit quaternion by conjugation.
fn invert_quat(q: FQuat) -> FQuat {
    let norm_sq = q.0[0] * q.0[0] + q.0[1] * q.0[1] + q.0[2] * q.0[2] + q.0[3] * q.0[3];
    if norm_sq <= SMALL_NUMBER {
        return FQuat([0.0, 0.0, 0.0, 1.0]);
    }
    let inv = 1.0 / norm_sq;
    FQuat([-q.0[0] * inv, -q.0[1] * inv, -q.0[2] * inv, q.0[3] * inv])
}

/// Compose `child * parent` (apply `child` first, then `parent`) matching UE 6 `FTransform::operator*`.
pub fn compose_transforms(child: FTransform, parent: FTransform) -> FTransform {
    let scaled_t = [
        child.translation[0] * parent.scale[0],
        child.translation[1] * parent.scale[1],
        child.translation[2] * parent.scale[2],
    ];
    let rot_t = rotate_vec(parent.rotation, scaled_t);
    FTransform {
        rotation: parent.rotation.compose(child.rotation),
        translation: [
            parent.translation[0] + rot_t[0],
            parent.translation[1] + rot_t[1],
            parent.translation[2] + rot_t[2],
        ],
        scale: [
            parent.scale[0] * child.scale[0],
            parent.scale[1] * child.scale[1],
            parent.scale[2] * child.scale[2],
        ],
    }
}

/// Compute the inverse of a non-degenerate `FTransform`.
pub fn inverse_transform(t: FTransform) -> Result<FTransform, String> {
    let inv_scale: FVector = std::array::from_fn(|axis| {
        if t.scale[axis].abs() > SMALL_NUMBER {
            1.0 / t.scale[axis]
        } else {
            0.0
        }
    });
    if t.scale.iter().any(|&s| s.abs() <= SMALL_NUMBER) {
        return Err(format!(
            "Cannot invert transform with zero scale {:?}",
            t.scale
        ));
    }
    let inv_rot = invert_quat(t.rotation);
    let neg_t = [-t.translation[0], -t.translation[1], -t.translation[2]];
    let rot_neg = rotate_vec(inv_rot, neg_t);
    Ok(FTransform {
        rotation: inv_rot,
        translation: [
            rot_neg[0] * inv_scale[0],
            rot_neg[1] * inv_scale[1],
            rot_neg[2] * inv_scale[2],
        ],
        scale: inv_scale,
    })
}

/// Transform hierarchy manipulation facade matching UE 6 `Chaos::Facades::FCollectionTransformFacade`.
pub struct FCollectionTransformFacade<'a> {
    collection: &'a mut FTransformCollectionData,
}

impl<'a> FCollectionTransformFacade<'a> {
    /// Bind a transform facade to a mutable `FTransformCollectionData`.
    pub fn new(collection: &'a mut FTransformCollectionData) -> Self {
        Self { collection }
    }

    /// Report whether transform, parent, and child arrays are valid and aligned.
    pub fn is_valid(&self) -> bool {
        let n = self.collection.transforms.len();
        self.collection.parents.len() == n && self.collection.children.len() == n
    }

    /// Reset a bone's local transform to identity.
    pub fn set_bone_transform_to_identity(&mut self, bone_idx: usize) -> Result<(), String> {
        let slot = self
            .collection
            .transforms
            .get_mut(bone_idx)
            .ok_or("Bone index out of range")?;
        *slot = FTransformCollectionData::identity_transform();
        Ok(())
    }

    /// Detect whether walking parent links from `node` enters a cycle.
    pub fn has_cycle_at(&self, node: usize) -> bool {
        let n = self.collection.parents.len();
        let mut walk = node as i32;
        for _ in 0..n {
            if walk == INDEX_NONE {
                return false;
            }
            let u = walk as usize;
            if u >= n {
                return false;
            }
            walk = self.collection.parents[u];
        }
        walk != INDEX_NONE
    }

    /// Detect whether any bone in `selected_bones` belongs to a parent cycle.
    pub fn has_cycle(&self, selected_bones: &[usize]) -> bool {
        selected_bones.iter().any(|&b| self.has_cycle_at(b))
    }

    /// Compute the collection-space (global) transform of a single bone by walking to its root.
    pub fn compute_collection_space_transform(
        &self,
        bone_idx: usize,
    ) -> Result<FTransform, String> {
        let n = self.collection.transforms.len();
        if bone_idx >= n {
            return Err(format!("Bone index {bone_idx} out of range (len={n})"));
        }
        let mut acc = self.collection.transforms[bone_idx];
        let mut parent = self.collection.parents[bone_idx];
        let mut steps = 0usize;
        while parent != INDEX_NONE {
            steps += 1;
            if steps > n {
                return Err(format!(
                    "Cycle detected while resolving global transform for {bone_idx}"
                ));
            }
            let p_idx = parent as usize;
            acc = compose_transforms(acc, self.collection.transforms[p_idx]);
            parent = self.collection.parents[p_idx];
        }
        Ok(acc)
    }

    /// Compute collection-space (global) transforms for all bones in the collection.
    pub fn compute_collection_space_transforms(&self) -> Result<Vec<FTransform>, String> {
        let n = self.collection.transforms.len();
        let mut globals = Vec::with_capacity(n);
        for idx in 0..n {
            globals.push(self.compute_collection_space_transform(idx)?);
        }
        Ok(globals)
    }

    /// Reparent a single child bone under `new_parent` while preserving its global transform.
    pub fn parent_transform(&mut self, new_parent: i32, child_idx: usize) -> Result<(), String> {
        self.parent_transforms(new_parent, &[child_idx])
    }

    /// Reparent `selected_bones` under `new_parent`, rebasing local transforms via `Global * ParentInverse`.
    pub fn parent_transforms(
        &mut self,
        new_parent: i32,
        selected_bones: &[usize],
    ) -> Result<(), String> {
        let n = self.collection.transforms.len();
        if new_parent < INDEX_NONE || (new_parent >= 0 && (new_parent as usize) >= n) {
            return Err(format!("Invalid new parent index {new_parent}"));
        }
        let globals = self.compute_collection_space_transforms()?;
        let parent_inv = if new_parent != INDEX_NONE {
            inverse_transform(globals[new_parent as usize])?
        } else {
            FTransformCollectionData::identity_transform()
        };

        for &bone_idx in selected_bones {
            if bone_idx >= n {
                return Err(format!("Selected bone index {bone_idx} out of range"));
            }
            let old_parent = self.collection.parents[bone_idx];
            if old_parent != INDEX_NONE {
                let op = old_parent as usize;
                if op < n {
                    self.collection.children[op].remove(&bone_idx);
                }
            }
            self.collection.parents[bone_idx] = new_parent;
            if new_parent != INDEX_NONE {
                self.collection.children[new_parent as usize].insert(bone_idx);
            }
            self.collection.transforms[bone_idx] =
                compose_transforms(globals[bone_idx], parent_inv);
        }

        if new_parent != INDEX_NONE && self.has_cycle_at(new_parent as usize) {
            return Err("Reparenting introduced a hierarchy cycle at target parent".into());
        }
        if self.has_cycle(selected_bones) {
            return Err("Reparenting introduced a hierarchy cycle in selected bones".into());
        }
        Ok(())
    }

    /// Detach `child_idx` from its current parent, promoting it to a root bone.
    pub fn unparent_transform(&mut self, child_idx: usize) -> Result<(), String> {
        self.parent_transform(INDEX_NONE, child_idx)
    }

    /// Ensure the collection has a single root by inserting a uniquely named wrapper root if needed.
    pub fn enforce_single_root(&mut self, root_name: &str) -> Result<Option<usize>, String> {
        let roots = {
            let hierarchy = FCollectionHierarchyFacade::new(self.collection);
            hierarchy.get_root_indices()
        };
        if roots.len() <= 1 {
            return Ok(None);
        }
        let mut unique_name = root_name.to_string();
        let mut suffix = 1usize;
        while self.collection.bone_names.contains(&unique_name) {
            unique_name = format!("{root_name}{suffix}");
            suffix += 1;
        }
        let new_root_idx = self.collection.transforms.len();
        self.collection
            .transforms
            .push(FTransformCollectionData::identity_transform());
        self.collection.parents.push(INDEX_NONE);
        self.collection.children.push(BTreeSet::new());
        self.collection.levels.push(INDEX_NONE);
        self.collection.bone_names.push(unique_name);
        self.parent_transforms(new_root_idx as i32, &roots)?;
        Ok(Some(new_root_idx))
    }

    /// Return `(min_level, max_level)` across all computed bone hierarchy levels.
    pub fn compute_levels_bounds(&self) -> Option<(i32, i32)> {
        let mut min_lvl = i32::MAX;
        let mut max_lvl = i32::MIN;
        for &lvl in &self.collection.levels {
            if lvl < min_lvl {
                min_lvl = lvl;
            }
            if lvl > max_lvl {
                max_lvl = lvl;
            }
        }
        if min_lvl <= max_lvl {
            Some((min_lvl, max_lvl))
        } else {
            None
        }
    }
}
