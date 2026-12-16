use crate::niagara_rigid_mesh_collision::{
    ERigidCollisionShape, FRigidCollisionPrimitive, FRigidMeshQueryResult,
    UNiagaraDataInterfaceRigidMeshCollisionQuery,
};

/// Single physics asset collision body bound to a bone index.
#[derive(Clone, Debug, PartialEq)]
pub struct FNDIPhysicsAssetBody {
    pub bone_index: i32,
    pub shape: ERigidCollisionShape,
    pub current_center: [f32; 3],
    pub previous_center: [f32; 3],
}

/// Per-instance runtime collision primitives extracted from a physics asset.
#[derive(Clone, Debug, Default)]
pub struct FNDIPhysicsAssetInstanceData {
    bodies: Vec<FNDIPhysicsAssetBody>,
    query: UNiagaraDataInterfaceRigidMeshCollisionQuery,
}

impl FNDIPhysicsAssetInstanceData {
    /// Update active physics bodies from skeletal bone transforms.
    pub fn update_bodies(&mut self, bodies: Vec<FNDIPhysicsAssetBody>) {
        self.bodies = bodies;
        let prims: Vec<FRigidCollisionPrimitive> = self
            .bodies
            .iter()
            .enumerate()
            .map(|(i, b)| FRigidCollisionPrimitive {
                component_id: i as u64,
                actor_tag: String::new(),
                component_tag: String::new(),
                b_movable: true,
                shape: b.shape,
                current_center: b.current_center,
                previous_center: b.previous_center,
            })
            .collect();
        self.query.b_only_use_moveable = false;
        self.query.collect_primitives(&prims);
    }

    /// Return number of box collision shapes.
    pub fn get_num_boxes(&self) -> u32 {
        self.query.arrays.element_offsets.sphere_offset
            - self.query.arrays.element_offsets.box_offset
    }

    /// Return number of sphere collision shapes.
    pub fn get_num_spheres(&self) -> u32 {
        self.query.arrays.element_offsets.capsule_offset
            - self.query.arrays.element_offsets.sphere_offset
    }

    /// Return number of capsule collision shapes.
    pub fn get_num_capsules(&self) -> u32 {
        self.query.arrays.element_offsets.num_elements
            - self.query.arrays.element_offsets.capsule_offset
    }

    /// Return total number of collision elements across boxes, spheres, and capsules.
    pub fn get_num_elements(&self) -> u32 {
        self.query.arrays.element_offsets.num_elements
    }

    /// Query the closest collision surface point, normal, distance, and velocity at `world_pos`.
    pub fn get_closest_point(&self, world_pos: [f32; 3], delta_time: f32) -> FRigidMeshQueryResult {
        self.query.query_closest_point(world_pos, delta_time)
    }

    /// Return the closest body index and its signed distance.
    pub fn get_closest_element(
        &self,
        world_pos: [f32; 3],
        delta_time: f32,
    ) -> Option<(usize, f32)> {
        let hit = self.query.query_closest_point(world_pos, delta_time);
        if hit.b_hit {
            Some((hit.component_id as usize, hit.signed_distance))
        } else {
            None
        }
    }

    /// Return the bone index associated with `body_index`.
    pub fn get_body_bone_index(&self, body_index: usize) -> Option<i32> {
        self.bodies.get(body_index).map(|b| b.bone_index)
    }
}

/// Niagara Data Interface querying a physics asset's articulated collision bodies (`UNiagaraDataInterfacePhysicsAsset`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfacePhysicsAsset {
    pub default_source_path: String,
    pub source_actor_path: String,
    pub b_use_previous_frame_transforms: bool,
}

impl UNiagaraDataInterfacePhysicsAsset {
    /// Construct a PhysicsAsset DI referencing `default_source_path`.
    pub fn new(default_source_path: impl Into<String>) -> Self {
        Self {
            default_source_path: default_source_path.into(),
            source_actor_path: String::new(),
            b_use_previous_frame_transforms: false,
        }
    }

    /// Initialize an empty per-instance physics asset collision table.
    pub fn init_per_instance_data(&self) -> FNDIPhysicsAssetInstanceData {
        FNDIPhysicsAssetInstanceData::default()
    }
}
