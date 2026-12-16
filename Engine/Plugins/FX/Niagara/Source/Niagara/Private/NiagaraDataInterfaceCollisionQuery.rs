use crate::niagara_collision_impl::{
    ENiagaraCollisionChannel, FNiagaraCollisionTrace, FNiagaraDiCollisionQueryBatch,
    FNiagaraLineTraceHit,
};

/// Common shader include path matching `NDICollisionQueryLocal::CommonShaderFile`.
pub const NDI_COLLISION_COMMON_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceCollisionQuery.ush";

/// Template shader path matching `NDICollisionQueryLocal::TemplateShaderFile`.
pub const NDI_COLLISION_TEMPLATE_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceCollisionQueryTemplate.ush";

/// GPU and CPU function names exposed by `UNiagaraDataInterfaceCollisionQuery`.
pub const QUERY_SCENE_DEPTH_GPU_NAME: &str = "QuerySceneDepthGPU";
/// Partial scene depth query function name.
pub const QUERY_SCENE_PARTIAL_DEPTH_GPU_NAME: &str = "QueryScenePartialDepthGPU";
/// Custom depth query function name.
pub const QUERY_CUSTOM_DEPTH_GPU_NAME: &str = "QueryCustomDepthGPU";
/// Mesh distance field query function name.
pub const QUERY_MESH_DISTANCE_FIELD_GPU_NAME: &str = "QueryMeshDistanceFieldGPU";
/// Synchronous CPU line trace function name.
pub const PERFORM_COLLISION_QUERY_SYNC_CPU_NAME: &str = "PerformCollisionQuerySyncCPU";
/// Asynchronous 1-frame-latency CPU line trace function name.
pub const PERFORM_COLLISION_QUERY_ASYNC_CPU_NAME: &str = "PerformCollisionQueryAsyncCPU";

/// Latest function schema version matching `FNiagaraCollisionDIFunctionVersion::LatestVersion`.
pub const NDI_COLLISION_FUNC_VERSION_LATEST: u32 = 6;

/// Single particle output produced by `PerformQuerySyncCPU` or `PerformQueryAsyncCPU`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FCollisionQueryCpuOutput {
    pub next_frame_query_id: i32,
    pub collision_valid: bool,
    pub inside_mesh: bool,
    pub collision_pos_sim: [f32; 3],
    pub collision_normal: [f32; 3],
    pub friction: f32,
    pub restitution: f32,
    pub physical_material_idx: i32,
}

/// Single particle input passed to `PerformQuerySyncCPU` or `PerformQueryAsyncCPU`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FCollisionQueryCpuInput {
    pub previous_frame_query_id: i32,
    pub start_pos_sim: [f32; 3],
    pub end_pos_sim: [f32; 3],
    pub trace_channel: ENiagaraCollisionChannel,
    pub skip_trace: bool,
    pub trace_complex: bool,
}

/// Per-instance collision query state matching `CQDIPerInstanceData`.
#[derive(Clone, Debug, Default)]
pub struct FCqdiPerInstanceData {
    pub system_instance_id: u64,
    pub lwc_tile_origin: [f64; 3],
    pub collision_batch: FNiagaraDiCollisionQueryBatch,
}

impl FCqdiPerInstanceData {
    /// Convert simulation-space position to world space using `lwc_tile_origin`.
    pub fn sim_to_world(&self, sim_pos: [f32; 3]) -> [f64; 3] {
        [
            f64::from(sim_pos[0]) + self.lwc_tile_origin[0],
            f64::from(sim_pos[1]) + self.lwc_tile_origin[1],
            f64::from(sim_pos[2]) + self.lwc_tile_origin[2],
        ]
    }

    /// Convert world-space position back to simulation space using `lwc_tile_origin`.
    pub fn world_to_sim(&self, world_pos: [f64; 3]) -> [f32; 3] {
        [
            (world_pos[0] - self.lwc_tile_origin[0]) as f32,
            (world_pos[1] - self.lwc_tile_origin[1]) as f32,
            (world_pos[2] - self.lwc_tile_origin[2]) as f32,
        ]
    }
}

/// Collision query data interface matching UE `UNiagaraDataInterfaceCollisionQuery`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceCollisionQuery {
    pub mesh_distance_fields_enabled: bool,
}

impl UNiagaraDataInterfaceCollisionQuery {
    /// Initialize per-instance data matching `InitPerInstanceData`.
    pub fn init_per_instance_data(
        &self,
        system_instance_id: u64,
        lwc_tile_origin: [f64; 3],
    ) -> FCqdiPerInstanceData {
        FCqdiPerInstanceData {
            system_instance_id,
            lwc_tile_origin,
            collision_batch: FNiagaraDiCollisionQueryBatch::default(),
        }
    }

    /// Collect completed async trace hits at the start of tick matching `PerInstanceTick`.
    pub fn per_instance_tick<F>(
        &self,
        inst: &mut FCqdiPerInstanceData,
        query_trace_data: F,
    ) -> usize
    where
        F: FnMut(u64) -> Option<Vec<FNiagaraLineTraceHit>>,
    {
        inst.collision_batch.collect_results(query_trace_data)
    }

    /// Dispatch queued async traces after simulation matching `PerInstanceTickPostSimulate`.
    pub fn per_instance_tick_post_simulate<F>(
        &self,
        inst: &mut FCqdiPerInstanceData,
        issue_async_trace: F,
    ) -> usize
    where
        F: FnMut(&FNiagaraCollisionTrace, usize) -> u64,
    {
        inst.collision_batch.dispatch_queries(issue_async_trace)
    }

    /// Execute synchronous CPU line traces matching `PerformQuerySyncCPU`.
    pub fn perform_query_sync_cpu<F>(
        &self,
        inst: &FCqdiPerInstanceData,
        inputs: &[FCollisionQueryCpuInput],
        mut sync_line_trace: F,
    ) -> Vec<FCollisionQueryCpuOutput>
    where
        F: FnMut(
            [f64; 3],
            [f64; 3],
            ENiagaraCollisionChannel,
            bool,
        ) -> Option<FNiagaraLineTraceHit>,
    {
        let mut outputs = Vec::with_capacity(inputs.len());
        for inp in inputs {
            if !inp.skip_trace
                && let Some(res) = inst.collision_batch.perform_query(
                    inst.sim_to_world(inp.start_pos_sim),
                    inst.sim_to_world(inp.end_pos_sim),
                    inp.trace_channel,
                    inp.trace_complex,
                    &mut sync_line_trace,
                )
            {
                outputs.push(FCollisionQueryCpuOutput {
                    next_frame_query_id: 0,
                    collision_valid: true,
                    inside_mesh: res.is_inside_mesh,
                    collision_pos_sim: inst.world_to_sim(res.collision_pos),
                    collision_normal: [
                        res.collision_normal[0] as f32,
                        res.collision_normal[1] as f32,
                        res.collision_normal[2] as f32,
                    ],
                    friction: res.friction,
                    restitution: res.restitution,
                    physical_material_idx: res.physical_material_idx as i32,
                });
            } else {
                outputs.push(FCollisionQueryCpuOutput::default());
            }
        }
        outputs
    }

    /// Submit next-frame async traces and fetch previous-frame hits matching `PerformQueryAsyncCPU`.
    pub fn perform_query_async_cpu(
        &self,
        inst: &mut FCqdiPerInstanceData,
        inputs: &[FCollisionQueryCpuInput],
    ) -> Vec<FCollisionQueryCpuOutput> {
        let mut outputs = Vec::with_capacity(inputs.len());
        for inp in inputs {
            let raw_id = if inp.skip_trace {
                None
            } else {
                inst.collision_batch.submit_query(
                    inst.sim_to_world(inp.start_pos_sim),
                    inst.sim_to_world(inp.end_pos_sim),
                    inp.trace_channel,
                    inp.trace_complex,
                )
            };
            // UE returns QueryID + 1 (0 when INDEX_NONE / skipped).
            let next_id = raw_id.map_or(0, |id| (id as i32) + 1);

            if inp.previous_frame_query_id > 0
                && let Some(res) = inst
                    .collision_batch
                    .get_query_result((inp.previous_frame_query_id - 1) as usize)
            {
                outputs.push(FCollisionQueryCpuOutput {
                    next_frame_query_id: next_id,
                    collision_valid: true,
                    inside_mesh: res.is_inside_mesh,
                    collision_pos_sim: inst.world_to_sim(res.collision_pos),
                    collision_normal: [
                        res.collision_normal[0] as f32,
                        res.collision_normal[1] as f32,
                        res.collision_normal[2] as f32,
                    ],
                    friction: res.friction,
                    restitution: res.restitution,
                    physical_material_idx: res.physical_material_idx as i32,
                });
            } else {
                outputs.push(FCollisionQueryCpuOutput {
                    next_frame_query_id: next_id,
                    ..Default::default()
                });
            }
        }
        outputs
    }

    /// Return whether `function_name` is supported in GPU HLSL (`GetFunctionHLSL`).
    pub fn supports_function_hlsl(&self, function_name: &str) -> bool {
        matches!(
            function_name,
            QUERY_SCENE_DEPTH_GPU_NAME
                | QUERY_SCENE_PARTIAL_DEPTH_GPU_NAME
                | QUERY_CUSTOM_DEPTH_GPU_NAME
                | QUERY_MESH_DISTANCE_FIELD_GPU_NAME
                | "IssueAsyncRayTraceGpu"
                | "CreateAsyncRayTraceGpu"
                | "ReserveAsyncRayTraceGpu"
                | "ReadAsyncRayTraceGpu"
        )
    }

    /// Validate editor function usage against distance field CVar (`ValidateFunction`).
    pub fn validate_function(&self, function_name: &str) -> Option<String> {
        if function_name == QUERY_MESH_DISTANCE_FIELD_GPU_NAME && !self.mesh_distance_fields_enabled
        {
            return Some(
                "Mesh distance field generation is disabled; Niagara cannot query the distance field."
                    .to_string(),
            );
        }
        None
    }

    /// Detect whether any CPU script calls CPU collision trace functions (`GetAssetTagsForContext`).
    pub fn has_cpu_collision_queries(registered_cpu_function_names: &[&str]) -> bool {
        registered_cpu_function_names.iter().any(|&name| {
            name == PERFORM_COLLISION_QUERY_SYNC_CPU_NAME
                || name == PERFORM_COLLISION_QUERY_ASYNC_CPU_NAME
        })
    }
}
