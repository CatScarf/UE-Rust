/// Offset ranges into sorted primitive arrays matching UE `FNDIRigidMeshCollisionElementOffset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDIRigidMeshCollisionElementOffset {
    pub box_offset: u32,
    pub sphere_offset: u32,
    pub capsule_offset: u32,
    pub num_elements: u32,
}

/// Analytic rigid-body collision primitive shape (static dispatch).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ERigidCollisionShape {
    Box { half_extents: [f32; 3] },
    Sphere { radius: f32 },
    Capsule { radius: f32, half_height: f32 },
}

/// Single rigid collision primitive with current and previous frame centers for velocity.
#[derive(Clone, Debug, PartialEq)]
pub struct FRigidCollisionPrimitive {
    pub component_id: u64,
    pub actor_tag: String,
    pub component_tag: String,
    pub b_movable: bool,
    pub shape: ERigidCollisionShape,
    pub current_center: [f32; 3],
    pub previous_center: [f32; 3],
}

/// Result of a closest-point / SDF query against rigid collision primitives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FRigidMeshQueryResult {
    pub b_hit: bool,
    pub signed_distance: f32,
    pub closest_point: [f32; 3],
    pub closest_normal: [f32; 3],
    pub closest_velocity: [f32; 3],
    pub component_id: u64,
}

/// Sorted collision primitive storage matching UE `FNDIRigidMeshCollisionArrays`.
#[derive(Clone, Debug, Default)]
pub struct FNDIRigidMeshCollisionArrays {
    pub element_offsets: FNDIRigidMeshCollisionElementOffset,
    pub primitives: Vec<FRigidCollisionPrimitive>,
    pub combined_bbox_min: [f32; 3],
    pub combined_bbox_max: [f32; 3],
}

impl FNDIRigidMeshCollisionArrays {
    /// Rebuild sorted primitive storage (boxes -> spheres -> capsules) and combined world AABB.
    pub fn rebuild(&mut self, incoming: &[FRigidCollisionPrimitive]) {
        let mut boxes = Vec::new();
        let mut spheres = Vec::new();
        let mut capsules = Vec::new();
        for p in incoming {
            match p.shape {
                ERigidCollisionShape::Box { .. } => boxes.push(p.clone()),
                ERigidCollisionShape::Sphere { .. } => spheres.push(p.clone()),
                ERigidCollisionShape::Capsule { .. } => capsules.push(p.clone()),
            }
        }
        let box_offset = 0u32;
        let sphere_offset = boxes.len() as u32;
        let capsule_offset = sphere_offset + spheres.len() as u32;
        let num_elements = capsule_offset + capsules.len() as u32;

        self.primitives.clear();
        self.primitives.extend(boxes);
        self.primitives.extend(spheres);
        self.primitives.extend(capsules);
        self.element_offsets = FNDIRigidMeshCollisionElementOffset {
            box_offset,
            sphere_offset,
            capsule_offset,
            num_elements,
        };

        if self.primitives.is_empty() {
            self.combined_bbox_min = [0.0; 3];
            self.combined_bbox_max = [0.0; 3];
            return;
        }
        let mut bmin = [f32::MAX; 3];
        let mut bmax = [f32::MIN; 3];
        for p in &self.primitives {
            let ext = match p.shape {
                ERigidCollisionShape::Box { half_extents } => half_extents,
                ERigidCollisionShape::Sphere { radius } => [radius; 3],
                ERigidCollisionShape::Capsule {
                    radius,
                    half_height,
                } => [radius, radius, radius + half_height],
            };
            for a in 0..3 {
                bmin[a] = bmin[a].min(p.current_center[a] - ext[a]);
                bmax[a] = bmax[a].max(p.current_center[a] + ext[a]);
            }
        }
        self.combined_bbox_min = bmin;
        self.combined_bbox_max = bmax;
    }
}

/// Evaluate exact SDF, closest surface point, and unit outward normal for one primitive.
fn eval_primitive_sdf(
    prim: &FRigidCollisionPrimitive,
    world_pos: [f32; 3],
    delta_time: f32,
) -> FRigidMeshQueryResult {
    let local = [
        world_pos[0] - prim.current_center[0],
        world_pos[1] - prim.current_center[1],
        world_pos[2] - prim.current_center[2],
    ];
    let (dist, normal, closest_local) = match prim.shape {
        ERigidCollisionShape::Sphere { radius } => {
            let len = (local[0] * local[0] + local[1] * local[1] + local[2] * local[2]).sqrt();
            let n = if len > 1e-6 {
                [local[0] / len, local[1] / len, local[2] / len]
            } else {
                [0.0, 0.0, 1.0]
            };
            (
                len - radius,
                n,
                [n[0] * radius, n[1] * radius, n[2] * radius],
            )
        }
        ERigidCollisionShape::Box { half_extents } => {
            let clamped = [
                local[0].clamp(-half_extents[0], half_extents[0]),
                local[1].clamp(-half_extents[1], half_extents[1]),
                local[2].clamp(-half_extents[2], half_extents[2]),
            ];
            let diff = [
                local[0] - clamped[0],
                local[1] - clamped[1],
                local[2] - clamped[2],
            ];
            let out_len = (diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt();
            if out_len > 1e-6 {
                (
                    out_len,
                    [diff[0] / out_len, diff[1] / out_len, diff[2] / out_len],
                    clamped,
                )
            } else {
                // Inside box: push out along nearest face axis
                let dx = half_extents[0] - local[0].abs();
                let dy = half_extents[1] - local[1].abs();
                let dz = half_extents[2] - local[2].abs();
                if dx <= dy && dx <= dz {
                    let s = if local[0] >= 0.0 { 1.0 } else { -1.0 };
                    (
                        -dx,
                        [s, 0.0, 0.0],
                        [s * half_extents[0], local[1], local[2]],
                    )
                } else if dy <= dz {
                    let s = if local[1] >= 0.0 { 1.0 } else { -1.0 };
                    (
                        -dy,
                        [0.0, s, 0.0],
                        [local[0], s * half_extents[1], local[2]],
                    )
                } else {
                    let s = if local[2] >= 0.0 { 1.0 } else { -1.0 };
                    (
                        -dz,
                        [0.0, 0.0, s],
                        [local[0], local[1], s * half_extents[2]],
                    )
                }
            }
        }
        ERigidCollisionShape::Capsule {
            radius,
            half_height,
        } => {
            let cz = local[2].clamp(-half_height, half_height);
            let diff = [local[0], local[1], local[2] - cz];
            let len = (diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt();
            let n = if len > 1e-6 {
                [diff[0] / len, diff[1] / len, diff[2] / len]
            } else {
                [1.0, 0.0, 0.0]
            };
            (
                len - radius,
                n,
                [n[0] * radius, n[1] * radius, cz + n[2] * radius],
            )
        }
    };
    let inv_dt = if delta_time > 1e-6 {
        1.0 / delta_time
    } else {
        0.0
    };
    let velocity = [
        (prim.current_center[0] - prim.previous_center[0]) * inv_dt,
        (prim.current_center[1] - prim.previous_center[1]) * inv_dt,
        (prim.current_center[2] - prim.previous_center[2]) * inv_dt,
    ];
    FRigidMeshQueryResult {
        b_hit: true,
        signed_distance: dist,
        closest_point: [
            prim.current_center[0] + closest_local[0],
            prim.current_center[1] + closest_local[1],
            prim.current_center[2] + closest_local[2],
        ],
        closest_normal: normal,
        closest_velocity: velocity,
        component_id: prim.component_id,
    }
}

/// Niagara Data Interface querying analytic rigid mesh collision primitives and SDFs.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceRigidMeshCollisionQuery {
    pub actor_tags: Vec<String>,
    pub component_tags: Vec<String>,
    pub b_only_use_moveable: bool,
    pub b_use_complex_collisions: bool,
    pub b_filter_by_object_type: bool,
    pub b_global_search_allowed: bool,
    pub arrays: FNDIRigidMeshCollisionArrays,
}

impl Default for UNiagaraDataInterfaceRigidMeshCollisionQuery {
    /// Construct a RigidMeshCollisionQuery DI matching UE 6 property defaults.
    fn default() -> Self {
        Self {
            actor_tags: Vec::new(),
            component_tags: Vec::new(),
            b_only_use_moveable: true,
            b_use_complex_collisions: false,
            b_filter_by_object_type: false,
            b_global_search_allowed: false,
            arrays: FNDIRigidMeshCollisionArrays::default(),
        }
    }
}

impl UNiagaraDataInterfaceRigidMeshCollisionQuery {
    /// Filter `candidates` by actor/component tags and mobility, rebuilding primitive arrays.
    pub fn collect_primitives(&mut self, candidates: &[FRigidCollisionPrimitive]) {
        let filtered: Vec<FRigidCollisionPrimitive> = candidates
            .iter()
            .filter(|p| {
                if self.b_only_use_moveable && !p.b_movable {
                    return false;
                }
                if !self.actor_tags.is_empty() && !self.actor_tags.contains(&p.actor_tag) {
                    return false;
                }
                if !self.component_tags.is_empty()
                    && !self.component_tags.contains(&p.component_tag)
                {
                    return false;
                }
                true
            })
            .cloned()
            .collect();
        self.arrays.rebuild(&filtered);
    }

    /// Query the closest collision surface across all collected primitives at `world_pos`.
    pub fn query_closest_point(
        &self,
        world_pos: [f32; 3],
        delta_time: f32,
    ) -> FRigidMeshQueryResult {
        let mut best = FRigidMeshQueryResult {
            signed_distance: f32::MAX,
            ..Default::default()
        };
        for prim in &self.arrays.primitives {
            let res = eval_primitive_sdf(prim, world_pos, delta_time);
            if res.signed_distance < best.signed_distance {
                best = res;
            }
        }
        best
    }
}
