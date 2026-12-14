use crate::reference_skeleton::FReferenceSkeleton;
use ue_core::transform::FTransform;

pub struct FSkeletonToMeshLinkup {
    mesh_to_skeleton: Vec<Option<usize>>,
    skeleton_to_mesh: Vec<Option<usize>>,
}

impl FSkeletonToMeshLinkup {
    /// Bind a reduced mesh by name while preserving both independent index spaces.
    pub fn build(skeleton: &FReferenceSkeleton, mesh: &FReferenceSkeleton) -> Result<Self, String> {
        let mut mesh_to_skeleton = Vec::with_capacity(mesh.bones().len());
        let mut skeleton_to_mesh = vec![None; skeleton.bones().len()];
        for (i, bone) in mesh.bones().iter().enumerate() {
            let slot = skeleton.find_bone_index(&bone.name);
            if let Some(j) = slot {
                skeleton_to_mesh[j] = Some(i);
            }
            mesh_to_skeleton.push(slot);
        }
        if mesh_to_skeleton.first() != Some(&Some(0)) {
            return Err("Mesh and skeleton lack a shared root".into());
        }
        for (i, bone) in mesh.bones().iter().enumerate().take(mesh.raw_count()) {
            let Some(target) = mesh_to_skeleton[i] else {
                continue;
            };
            let mut parent = bone.parent_index;
            while let Some(p) = parent {
                if let Some(ancestor) = mesh_to_skeleton[p] {
                    if skeleton.depth_between(target, ancestor).is_none() {
                        return Err(format!("Incompatible parent of {}", bone.name));
                    }
                    break;
                }
                parent = mesh.bones()[p].parent_index;
            }
        }
        Ok(Self {
            mesh_to_skeleton,
            skeleton_to_mesh,
        })
    }

    /// Resolve a mesh bone to its animation track index.
    pub fn skeleton_index(&self, mesh: usize) -> Option<usize> {
        self.mesh_to_skeleton.get(mesh).copied().flatten()
    }

    /// Resolve a skeleton track to the mesh without substituting the root for missing bones.
    pub fn mesh_index(&self, skeleton: usize) -> Option<usize> {
        self.skeleton_to_mesh.get(skeleton).copied().flatten()
    }

    /// Transfer component-space tracks through a reduced hierarchy, retaining unmapped bind bones.
    pub fn transfer(
        &self,
        source: &FCSPose<'_>,
        destination: &mut FCSPose<'_>,
    ) -> Result<(), String> {
        self.transfer_components(source.component(), destination)
            .map_err(|e| format!("Transfer skeleton pose: {e}"))
    }

    /// Apply cached component transforms directly to a reduced mesh hierarchy.
    pub fn transfer_components(
        &self,
        source: &[FTransform],
        destination: &mut FCSPose<'_>,
    ) -> Result<(), String> {
        if source.len() != self.skeleton_to_mesh.len()
            || destination.component.len() != self.mesh_to_skeleton.len()
        {
            return Err("Pose and linkup bone counts differ".into());
        }
        let raw = destination.reference.raw_count();
        for i in 0..raw {
            let parent = destination.reference.bones()[i].parent_index;
            if let Some(slot) = self.mesh_to_skeleton[i] {
                let absolute = source[slot];
                destination.local[i] =
                    parent.map_or(absolute, |p| absolute.relative_to(destination.component[p]));
                destination.component[i] = absolute;
            } else {
                let local = destination.reference.ref_bone_pose()[i];
                destination.local[i] = local;
                destination.component[i] =
                    parent.map_or(local, |p| destination.component[p].child(local, [false; 3]));
            }
        }
        destination.update_virtual_bones();
        Ok(())
    }
}

pub struct FCSPose<'a> {
    reference: &'a FReferenceSkeleton,
    local: Vec<FTransform>,
    component: Vec<FTransform>,
}

impl<'a> FCSPose<'a> {
    /// Allocate pose storage once and initialize it from the authored bind pose.
    pub fn new(reference: &'a FReferenceSkeleton) -> Self {
        let local = reference.ref_bone_pose().to_vec();
        let mut pose = Self {
            reference,
            component: local.clone(),
            local,
        };
        pose.update_component_space();
        pose
    }

    /// Evaluate directly into an existing pose pair and return the storage even on failure.
    pub fn evaluate_into(
        reference: &'a FReferenceSkeleton,
        local: &mut Vec<FTransform>,
        component: &mut Vec<FTransform>,
        sample: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if local.len() != reference.bones().len() || component.len() != local.len() {
            return Err("Pose storage does not match skeleton".into());
        }
        let mut pose = Self {
            reference,
            local: std::mem::take(local),
            component: std::mem::take(component),
        };
        let result = sample(&mut pose);
        *local = pose.local;
        *component = pose.component;
        result.map_err(|e| format!("Evaluate pose storage: {e}"))
    }

    /// Expose authored local transforms for animation track sampling.
    pub fn local_mut(&mut self) -> &mut [FTransform] {
        &mut self.local[..self.reference.raw_count()]
    }

    /// Expose the full local pose after virtual-bone expansion.
    pub fn local(&self) -> &[FTransform] {
        &self.local
    }

    /// Borrow the most recently evaluated component transforms.
    pub fn component(&self) -> &[FTransform] {
        &self.component
    }

    /// Replace authored tracks from a named retarget pose without reallocating.
    pub fn set_pose(&mut self, tracks: &[FTransform]) -> Result<(), String> {
        let raw = self.reference.raw_count();
        if tracks.len() != raw && tracks.len() != self.local.len() {
            return Err(format!("Expected {raw} tracks, received {}", tracks.len()));
        }
        self.local[..raw].copy_from_slice(&tracks[..raw]);
        self.update_component_space();
        Ok(())
    }

    /// Apply the rig to global transforms, restoring local keys and derived virtual bones afterwards.
    pub(crate) fn solve_rig(
        &mut self,
        rig: &mut control_rig::UControlRig,
        world: &crate::UWorld,
        component: FTransform,
        dt: f32,
    ) -> Result<(), String> {
        let count = self.reference.raw_count();
        rig.evaluate(&mut self.component[..count], component, world, dt)
            .map_err(|e| format!("Forward pose: {e}"))?;
        for (i, bone) in self.reference.bones()[..count].iter().enumerate() {
            let transform = self.component[i];
            self.local[i] = bone.parent_index.map_or(transform, |parent| {
                transform.relative_to(self.component[parent])
            })
        }
        self.update_virtual_bones();
        Ok(())
    }

    /// Accumulate local translations, rotations and scales in parent order.
    pub fn update_component_space(&mut self) {
        for (i, bone) in self
            .reference
            .bones()
            .iter()
            .take(self.reference.raw_count())
            .enumerate()
        {
            let local = self.local[i];
            self.component[i] = bone
                .parent_index
                .map_or(local, |p| self.component[p].child(local, [false; 3]));
        }
        self.update_virtual_bones();
    }

    /// Recompute virtual tracks from the animated source and target, including chained links.
    fn update_virtual_bones(&mut self) {
        for v in self.reference.virtual_bones() {
            self.component[v.bone] = self.component[v.target];
            self.local[v.bone] = self.component[v.target].relative_to(self.component[v.source]);
        }
    }

    /// Interpolate one pair of local keys along the shortest quaternion arc.
    pub(crate) fn interpolate(
        x: FTransform,
        y: FTransform,
        alpha: f64,
    ) -> Result<FTransform, String> {
        let mut out = FTransform::identity();
        let dot = x
            .rotation
            .0
            .iter()
            .zip(y.rotation.0)
            .map(|(a, b)| a * b)
            .sum::<f64>();
        let weight = if dot < 0. { -alpha } else { alpha };
        let mut q: [f64; 4] =
            std::array::from_fn(|i| x.rotation.0[i] * (1. - alpha) + y.rotation.0[i] * weight);
        let norm = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !norm.is_finite() || norm <= f64::EPSILON {
            return Err("Invalid pose rotation".into());
        }
        for n in &mut q {
            *n /= norm
        }
        out.rotation.0 = q;
        out.translation = std::array::from_fn(|i| {
            x.translation[i] + alpha * (y.translation[i] - x.translation[i])
        });
        out.scale = std::array::from_fn(|i| x.scale[i] + alpha * (y.scale[i] - x.scale[i]));
        Ok(out)
    }

    /// Blend local poses with shortest-arc quaternion interpolation and normalized output.
    pub fn blend(&mut self, a: &[FTransform], b: &[FTransform], alpha: f64) -> Result<(), String> {
        self.blend_with_root(a, b, alpha, None)
            .map_err(|e| format!("Pose blend: {e}"))
    }

    /// Replace the motion root before accumulating descendants and virtual bones.
    pub(crate) fn blend_with_root(
        &mut self,
        a: &[FTransform],
        b: &[FTransform],
        alpha: f64,
        root: Option<FTransform>,
    ) -> Result<(), String> {
        let size = self.reference.raw_count();
        if a.len() < size || b.len() < size || !alpha.is_finite() {
            return Err(format!(
                "Invalid blend of {} and {} tracks at {alpha}",
                a.len(),
                b.len()
            ));
        }
        let alpha = alpha.clamp(0., 1.);
        for ((out, x), y) in self.local_mut().iter_mut().zip(a).zip(b) {
            *out = Self::interpolate(*x, *y, alpha).map_err(|e| format!("Blend bone: {e}"))?;
        }
        if let Some(transform) = root {
            *self
                .local_mut()
                .first_mut()
                .ok_or("Root lock requires a skeleton")? = transform;
        }
        self.update_component_space();
        Ok(())
    }
}
