use crate::niagara_collision::{
    FCollisionWorldProvider, FNiagaraDICollisionQueryBatch, FNiagaraDICollsionQueryResult,
};
use crate::vector_vm::{FVMExternalFunction, FVMUserPtr, FVectorVMExternalFunctionContext};
use std::sync::{Arc, Mutex};

const NIAGARA_TRUE: u32 = u32::MAX;
const NIAGARA_FALSE: u32 = 0;

/// Function signature descriptor exposed by `UNiagaraDataInterfaceCollisionQuery`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FCollisionQueryFunctionDesc {
    pub name: &'static str,
    pub b_supports_cpu: bool,
    pub b_supports_gpu: bool,
    pub num_inputs: usize,
    pub num_outputs: usize,
}

/// Per-instance CPU data storing LWC origin offset and collision batch state.
#[derive(Clone)]
pub struct FCQDIPerInstanceData {
    pub system_instance_id: u64,
    pub lwc_tile_offset: [f64; 3],
    pub collision_batch: FNiagaraDICollisionQueryBatch,
}

impl Default for FCQDIPerInstanceData {
    /// Construct uninitialized per-instance collision query data.
    fn default() -> Self {
        Self {
            system_instance_id: 0,
            lwc_tile_offset: [0.0; 3],
            collision_batch: FNiagaraDICollisionQueryBatch::default(),
        }
    }
}

impl FCQDIPerInstanceData {
    /// Convert a simulation-space position to world space using the instance LWC tile offset.
    pub fn convert_sim_pos_to_world(&self, sim_pos: [f32; 3]) -> [f64; 3] {
        [
            self.lwc_tile_offset[0] + f64::from(sim_pos[0]),
            self.lwc_tile_offset[1] + f64::from(sim_pos[1]),
            self.lwc_tile_offset[2] + f64::from(sim_pos[2]),
        ]
    }

    /// Convert a world-space position back into simulation space using the instance LWC tile offset.
    pub fn convert_world_pos_to_sim(&self, world_pos: [f64; 3]) -> [f32; 3] {
        [
            (world_pos[0] - self.lwc_tile_offset[0]) as f32,
            (world_pos[1] - self.lwc_tile_offset[1]) as f32,
            (world_pos[2] - self.lwc_tile_offset[2]) as f32,
        ]
    }
}

/// Niagara data interface providing synchronous and async CPU world traces and GPU depth/DF tags.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceCollisionQuery {
    pub b_enable_distance_field: bool,
}

impl UNiagaraDataInterfaceCollisionQuery {
    pub const SCENE_DEPTH_NAME: &'static str = "QuerySceneDepthGPU";
    pub const SCENE_PARTIAL_DEPTH_NAME: &'static str = "QueryScenePartialDepthGPU";
    pub const CUSTOM_DEPTH_NAME: &'static str = "QueryCustomDepthGPU";
    pub const DISTANCE_FIELD_NAME: &'static str = "QueryMeshDistanceFieldGPU";
    pub const SYNC_TRACE_NAME: &'static str = "PerformCollisionQuerySyncCPU";
    pub const ASYNC_TRACE_NAME: &'static str = "PerformCollisionQueryAsyncCPU";

    /// Construct a collision query data interface.
    pub fn new() -> Self {
        Self {
            b_enable_distance_field: false,
        }
    }

    /// Initialize per-instance collision batch and world provider.
    pub fn init_per_instance_data(
        &self,
        instance_id: u64,
        lwc_tile_offset: [f64; 3],
        world: Option<Arc<dyn FCollisionWorldProvider>>,
    ) -> FCQDIPerInstanceData {
        let mut data = FCQDIPerInstanceData {
            system_instance_id: instance_id,
            lwc_tile_offset,
            collision_batch: FNiagaraDICollisionQueryBatch::default(),
        };
        data.collision_batch.init(instance_id, world);
        data
    }

    /// Pre-simulate tick collecting completed previous-frame async trace results.
    pub fn per_instance_tick(
        &self,
        instance_data: &mut FCQDIPerInstanceData,
        _delta_seconds: f32,
    ) -> bool {
        instance_data.collision_batch.collect_results();
        false
    }

    /// Post-simulate tick swapping trace buffers, dispatching queued queries, and clearing write buffer.
    pub fn per_instance_tick_post_simulate(
        &self,
        instance_data: &mut FCQDIPerInstanceData,
        _delta_seconds: f32,
    ) -> bool {
        instance_data.collision_batch.dispatch_queries();
        instance_data.collision_batch.clear_write();
        false
    }

    /// Whether global distance field GPU data is required by this interface.
    pub fn requires_global_distance_field(&self) -> bool {
        true
    }

    /// Whether scene depth buffer GPU data is required by this interface.
    pub fn requires_depth_buffer(&self) -> bool {
        true
    }

    /// Validate whether a GPU function signature can be evaluated in the active configuration.
    pub fn validate_function(&self, function_name: &str) -> Result<(), String> {
        if function_name == Self::DISTANCE_FIELD_NAME && !self.b_enable_distance_field {
            return Err("Global mesh distance field generation is not enabled".into());
        }
        Ok(())
    }

    /// Enumerate supported CPU and GPU collision query function signatures.
    pub fn get_functions() -> Vec<FCollisionQueryFunctionDesc> {
        vec![
            FCollisionQueryFunctionDesc {
                name: Self::SCENE_DEPTH_NAME,
                b_supports_cpu: false,
                b_supports_gpu: true,
                num_inputs: 3,
                num_outputs: 10,
            },
            FCollisionQueryFunctionDesc {
                name: Self::SCENE_PARTIAL_DEPTH_NAME,
                b_supports_cpu: false,
                b_supports_gpu: true,
                num_inputs: 3,
                num_outputs: 10,
            },
            FCollisionQueryFunctionDesc {
                name: Self::CUSTOM_DEPTH_NAME,
                b_supports_cpu: false,
                b_supports_gpu: true,
                num_inputs: 3,
                num_outputs: 10,
            },
            FCollisionQueryFunctionDesc {
                name: Self::DISTANCE_FIELD_NAME,
                b_supports_cpu: false,
                b_supports_gpu: true,
                num_inputs: 3,
                num_outputs: 5,
            },
            FCollisionQueryFunctionDesc {
                name: Self::SYNC_TRACE_NAME,
                b_supports_cpu: true,
                b_supports_gpu: false,
                num_inputs: 9,
                num_outputs: 11,
            },
            FCollisionQueryFunctionDesc {
                name: Self::ASYNC_TRACE_NAME,
                b_supports_cpu: true,
                b_supports_gpu: false,
                num_inputs: 10,
                num_outputs: 12,
            },
        ]
    }

    /// Bind a VectorVM external callback for the requested CPU collision query function.
    pub fn get_vm_external_function(
        function_name: &str,
        user_ptr_index: usize,
    ) -> Option<FVMExternalFunction> {
        if function_name == Self::SYNC_TRACE_NAME {
            Some(Arc::new(move |ctx| {
                perform_query_sync_cpu_vm(ctx, user_ptr_index);
            }))
        } else if function_name == Self::ASYNC_TRACE_NAME {
            Some(Arc::new(move |ctx| {
                perform_query_async_cpu_vm(ctx, user_ptr_index);
            }))
        } else {
            None
        }
    }

    /// Execute `PerformCollisionQuerySyncCPU` outside a VectorVM bytecode loop.
    pub fn perform_query_sync_cpu(
        instance_data: &FCQDIPerInstanceData,
        start_pos: [f32; 3],
        end_pos: [f32; 3],
        trace_channel: i32,
        b_skip_trace: bool,
        b_trace_complex: bool,
    ) -> (bool, FNiagaraDICollsionQueryResult) {
        if b_skip_trace
            || start_pos.iter().any(|v| v.is_nan())
            || end_pos.iter().any(|v| v.is_nan())
        {
            return (false, FNiagaraDICollsionQueryResult::default());
        }
        let world_start = instance_data.convert_sim_pos_to_world(start_pos);
        let world_end = instance_data.convert_sim_pos_to_world(end_pos);
        if let Some(hit) = instance_data.collision_batch.perform_query(
            world_start,
            world_end,
            trace_channel,
            b_trace_complex,
        ) {
            return (true, hit);
        }
        (false, FNiagaraDICollsionQueryResult::default())
    }
}

/// Write resolved hit outputs (or defaults) for a single VM instance slot.
#[allow(clippy::too_many_arguments)]
fn write_collision_outputs(
    instance: usize,
    hit: Option<(&FNiagaraDICollsionQueryResult, &FCQDIPerInstanceData)>,
    out_valid: &crate::vector_vm::FVectorVMExternalRegister,
    out_inside: &crate::vector_vm::FVectorVMExternalRegister,
    out_pos: [&crate::vector_vm::FVectorVMExternalRegister; 3],
    out_normal: [&crate::vector_vm::FVectorVMExternalRegister; 3],
    out_friction: &crate::vector_vm::FVectorVMExternalRegister,
    out_restitution: &crate::vector_vm::FVectorVMExternalRegister,
    out_phys_idx: &crate::vector_vm::FVectorVMExternalRegister,
) {
    if let Some((res, data)) = hit {
        out_valid.set_u32(instance, NIAGARA_TRUE);
        out_inside.set_u32(
            instance,
            if res.is_inside_mesh {
                NIAGARA_TRUE
            } else {
                NIAGARA_FALSE
            },
        );
        let sim_pos = data.convert_world_pos_to_sim(res.collision_pos);
        for axis in 0..3 {
            out_pos[axis].set_f32(instance, sim_pos[axis]);
            out_normal[axis].set_f32(instance, res.collision_normal[axis] as f32);
        }
        out_friction.set_f32(instance, res.friction);
        out_restitution.set_f32(instance, res.restitution);
        out_phys_idx.set_u32(instance, res.physical_material_idx as u32);
    } else {
        out_valid.set_u32(instance, NIAGARA_FALSE);
        out_inside.set_u32(instance, NIAGARA_FALSE);
        for axis in 0..3 {
            out_pos[axis].set_f32(instance, 0.0);
            out_normal[axis].set_f32(instance, 0.0);
        }
        out_friction.set_f32(instance, 0.0);
        out_restitution.set_f32(instance, 0.0);
        out_phys_idx.set_u32(instance, 0);
    }
}

/// Execute `PerformCollisionQuerySyncCPU` over a VectorVM chunk.
pub fn perform_query_sync_cpu_vm(
    context: &mut FVectorVMExternalFunctionContext,
    user_ptr_index: usize,
) {
    let sx = context.get_next_register();
    let sy = context.get_next_register();
    let sz = context.get_next_register();
    let ex = context.get_next_register();
    let ey = context.get_next_register();
    let ez = context.get_next_register();
    let channel = context.get_next_register();
    let skip = context.get_next_register();
    let complex = context.get_next_register();

    let out_valid = context.get_next_register();
    let out_inside = context.get_next_register();
    let out_px = context.get_next_register();
    let out_py = context.get_next_register();
    let out_pz = context.get_next_register();
    let out_nx = context.get_next_register();
    let out_ny = context.get_next_register();
    let out_nz = context.get_next_register();
    let out_friction = context.get_next_register();
    let out_restitution = context.get_next_register();
    let out_phys_idx = context.get_next_register();

    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_ref::<FCQDIPerInstanceData>() else {
        return;
    };

    for instance in 0..context.get_num_instances() {
        let start = [
            sx.get_f32(instance),
            sy.get_f32(instance),
            sz.get_f32(instance),
        ];
        let end = [
            ex.get_f32(instance),
            ey.get_f32(instance),
            ez.get_f32(instance),
        ];
        let is_skip = skip.get_u32(instance) != NIAGARA_FALSE;
        let is_complex = complex.get_u32(instance) != NIAGARA_FALSE;
        let (ok, res) = UNiagaraDataInterfaceCollisionQuery::perform_query_sync_cpu(
            data,
            start,
            end,
            channel.get_u32(instance) as i32,
            is_skip,
            is_complex,
        );
        let hit = if ok { Some((&res, data)) } else { None };
        write_collision_outputs(
            instance,
            hit,
            &out_valid,
            &out_inside,
            [&out_px, &out_py, &out_pz],
            [&out_nx, &out_ny, &out_nz],
            &out_friction,
            &out_restitution,
            &out_phys_idx,
        );
    }
}

/// Execute `PerformCollisionQueryAsyncCPU` over a VectorVM chunk with 1-frame query ID pipelining.
pub fn perform_query_async_cpu_vm(
    context: &mut FVectorVMExternalFunctionContext,
    user_ptr_index: usize,
) {
    let in_id = context.get_next_register();
    let sx = context.get_next_register();
    let sy = context.get_next_register();
    let sz = context.get_next_register();
    let ex = context.get_next_register();
    let ey = context.get_next_register();
    let ez = context.get_next_register();
    let channel = context.get_next_register();
    let skip = context.get_next_register();
    let complex = context.get_next_register();

    let out_next_id = context.get_next_register();
    let out_valid = context.get_next_register();
    let out_inside = context.get_next_register();
    let out_px = context.get_next_register();
    let out_py = context.get_next_register();
    let out_pz = context.get_next_register();
    let out_nx = context.get_next_register();
    let out_ny = context.get_next_register();
    let out_nz = context.get_next_register();
    let out_friction = context.get_next_register();
    let out_restitution = context.get_next_register();
    let out_phys_idx = context.get_next_register();

    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let mut guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_mut::<FCQDIPerInstanceData>() else {
        return;
    };

    for instance in 0..context.get_num_instances() {
        let start = [
            sx.get_f32(instance),
            sy.get_f32(instance),
            sz.get_f32(instance),
        ];
        let end = [
            ex.get_f32(instance),
            ey.get_f32(instance),
            ez.get_f32(instance),
        ];
        let is_skip = skip.get_u32(instance) != NIAGARA_FALSE;
        let is_complex = complex.get_u32(instance) != NIAGARA_FALSE;
        let query_id =
            if is_skip || start.iter().any(|v| v.is_nan()) || end.iter().any(|v| v.is_nan()) {
                -1
            } else {
                data.collision_batch.submit_query(
                    data.convert_sim_pos_to_world(start),
                    data.convert_sim_pos_to_world(end),
                    channel.get_u32(instance) as i32,
                    is_complex,
                )
            };
        out_next_id.set_u32(instance, query_id.saturating_add(1) as u32);
        let prev_id = in_id.get_u32(instance) as i32;
        let prev_res = if prev_id > 0 {
            data.collision_batch.get_query_result(prev_id - 1)
        } else {
            None
        };
        let hit = prev_res.as_ref().map(|res| (res, &*data));
        write_collision_outputs(
            instance,
            hit,
            &out_valid,
            &out_inside,
            [&out_px, &out_py, &out_pz],
            [&out_nx, &out_ny, &out_nz],
            &out_friction,
            &out_restitution,
            &out_phys_idx,
        );
    }
}

/// Construct a thread-safe boxed user pointer for `FCQDIPerInstanceData`.
pub fn make_collision_query_user_ptr(data: FCQDIPerInstanceData) -> FVMUserPtr {
    Arc::new(Mutex::new(data))
}
