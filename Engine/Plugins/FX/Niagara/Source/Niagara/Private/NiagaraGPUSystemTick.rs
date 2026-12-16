use crate::simulation_stage_compile_data::{
    ENiagaraGpuDispatchType, ENiagaraIterationSource, ENiagaraSimStageExecuteBehavior,
};
use hashbrown::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

static EMIT_GPU_TICK_GEN_ERRORS: AtomicBool = AtomicBool::new(true);

/// Packed per-system-instance data interface payload matching `FNiagaraComputeDataInterfaceInstanceData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraComputeDataInterfaceInstanceData {
    pub per_instance_data_for_rt: Vec<u8>,
    pub interface_proxies_to_offsets: HashMap<u64, usize>,
    pub per_instance_data_size: u32,
    pub instances: u32,
}

/// Per-stage dispatch metadata for one GPU emitter matching `FNiagaraComputeInstanceData::FPerStageInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FPerStageInfo {
    pub sim_stage_index: u16,
    pub num_iterations: u16,
    pub loop_index: u16,
    pub num_loops: u16,
    pub element_count_xyz: [i32; 3],
}

/// Loop descriptor spanning `[start_stage_index..=end_stage_index]` matching `FNiagaraSimStageExecutionLoopData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimStageExecutionLoopData {
    pub num_loops_binding: String,
    pub num_loops: i32,
    pub start_stage_index: usize,
    pub end_stage_index: usize,
}

/// Stage metadata evaluated on game-thread tick matching `FSimulationStageMetaData`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FSimulationStageMetaData {
    pub execute_behavior: ENiagaraSimStageExecuteBehavior,
    pub enabled_binding: String,
    pub num_iterations_binding: String,
    pub num_iterations: i32,
    pub iteration_source_type: ENiagaraIterationSource,
    pub gpu_dispatch_type: ENiagaraGpuDispatchType,
    pub element_count: [i32; 3],
    pub element_count_x_binding: String,
    pub element_count_y_binding: String,
    pub element_count_z_binding: String,
    pub output_di_proxies: Vec<u64>,
    pub input_di_proxies: Vec<u64>,
    pub iteration_di_proxy: Option<u64>,
}

impl Default for FSimulationStageMetaData {
    /// Construct a default always-run particle simulation stage.
    fn default() -> Self {
        Self {
            execute_behavior: ENiagaraSimStageExecuteBehavior::Always,
            enabled_binding: String::new(),
            num_iterations_binding: String::new(),
            num_iterations: 1,
            iteration_source_type: ENiagaraIterationSource::Particles,
            gpu_dispatch_type: ENiagaraGpuDispatchType::OneD,
            element_count: [1, 1, 1],
            element_count_x_binding: String::new(),
            element_count_y_binding: String::new(),
            element_count_z_binding: String::new(),
            output_di_proxies: Vec::new(),
            input_di_proxies: Vec::new(),
            iteration_di_proxy: None,
        }
    }
}

impl FSimulationStageMetaData {
    /// Return true when this stage should execute given `b_reset_data` matching `ShouldRunStage`.
    pub fn should_run_stage(&self, b_reset_data: bool) -> bool {
        match self.execute_behavior {
            ENiagaraSimStageExecuteBehavior::Always => true,
            ENiagaraSimStageExecuteBehavior::OnSimulationReset => b_reset_data,
            ENiagaraSimStageExecuteBehavior::NotOnSimulationReset => !b_reset_data,
        }
    }
}

/// Bound parameter overrides read while building GPU stage dispatches.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraGpuStageParamValues {
    pub int_params: HashMap<String, i32>,
    pub bool_params: HashMap<String, bool>,
}

/// Per-emitter GPU spawn parameters matching `FNiagaraGpuSpawnInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraGpuSpawnInfo {
    pub event_spawn_total: u32,
    pub spawn_rate_instances: u32,
    pub max_particle_count: u32,
}

/// Input emitter description used to construct a `FNiagaraGPUSystemTick`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraGpuEmitterTickInput {
    pub emitter_index: usize,
    pub is_complete: bool,
    pub is_gpu_sim: bool,
    pub has_ticked: bool,
    pub has_interpolation_parameters: bool,
    pub reset_pending: bool,
    pub start_new_overlap_group: bool,
    pub particle_count_read_fence: u32,
    pub spawn_info: FNiagaraGpuSpawnInfo,
    pub emitter_param_curr: Vec<u8>,
    pub emitter_param_prev: Vec<u8>,
    pub external_param_curr: Vec<u8>,
    pub external_param_prev: Vec<u8>,
    pub external_cbuffer_used: [bool; 2],
    pub data_interface_proxies: Vec<Option<u64>>,
    pub iteration_di_proxies: Vec<u64>,
    pub execution_loops: Vec<FNiagaraSimStageExecutionLoopData>,
    pub sim_stage_meta_data: Vec<FSimulationStageMetaData>,
    pub bound_params: FNiagaraGpuStageParamValues,
}

/// Per-emitter packed compute dispatch record matching `FNiagaraComputeInstanceData`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraComputeInstanceData {
    pub emitter_index: usize,
    pub spawn_info: FNiagaraGpuSpawnInfo,
    pub emitter_param_data: Vec<u8>,
    pub external_param_data: Vec<u8>,
    pub external_cbuffer_size: usize,
    pub external_cbuffer_used: [bool; 2],
    pub has_interpolation_parameters: bool,
    pub data_interface_proxies: Vec<u64>,
    pub iteration_data_interface_proxies: Vec<u64>,
    pub sim_stage_meta_data: Vec<FSimulationStageMetaData>,
    pub per_stage_info: Vec<FPerStageInfo>,
    pub particle_count_fence: u32,
    pub total_dispatches: u32,
    pub b_reset_data: bool,
    pub b_start_new_overlap_group: bool,
    pub b_has_multiple_stages: bool,
}

impl FNiagaraComputeInstanceData {
    /// Return true when `di_proxy` is an output of `current_stage` matching `IsOutputStage`.
    pub fn is_output_stage(&self, di_proxy: u64, current_stage: usize) -> bool {
        self.sim_stage_meta_data
            .get(current_stage)
            .is_some_and(|m| m.output_di_proxies.contains(&di_proxy))
    }

    /// Return true when `di_proxy` is an input of `current_stage` matching `IsInputStage`.
    pub fn is_input_stage(&self, di_proxy: u64, current_stage: usize) -> bool {
        self.sim_stage_meta_data
            .get(current_stage)
            .is_some_and(|m| m.input_di_proxies.contains(&di_proxy))
    }

    /// Return true when `di_proxy` is the iteration source of `current_stage` matching `IsIterationStage`.
    pub fn is_iteration_stage(&self, di_proxy: u64, current_stage: usize) -> bool {
        self.sim_stage_meta_data
            .get(current_stage)
            .is_some_and(|m| m.iteration_di_proxy == Some(di_proxy))
    }

    /// Return the iteration RW data interface proxy for `sim_stage_index` matching `FindIterationInterface`.
    pub fn find_iteration_interface(&self, sim_stage_index: usize) -> Option<u64> {
        self.sim_stage_meta_data
            .get(sim_stage_index)
            .and_then(|m| m.iteration_di_proxy)
    }
}

/// Uniform buffer slice built on the render thread matching `ExternalUnformBuffers_RT`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuUniformBuffer {
    pub bytes: Vec<u8>,
    pub is_single_frame: bool,
}

/// Game-thread to render-thread GPU tick packet matching UE `FNiagaraGPUSystemTick`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraGPUSystemTick {
    pub system_instance_id: u64,
    pub di_instance_data: Option<FNiagaraComputeDataInterfaceInstanceData>,
    pub instances: Vec<FNiagaraComputeInstanceData>,
    pub global_param_data: Vec<u8>,
    pub system_param_data: Vec<u8>,
    pub owner_param_data: Vec<u8>,
    pub external_uniform_buffers_rt: Vec<Option<FNiagaraGpuUniformBuffer>>,
    pub total_dispatches: u32,
    pub b_is_final_tick: bool,
    pub b_has_interpolated_parameters: bool,
    pub b_has_errors: bool,
}

impl FNiagaraGPUSystemTick {
    /// Configure `fx.Niagara.Logging.EmitGPUGenTickErrors` CVar.
    pub fn set_emit_gpu_tick_gen_errors(enabled: bool) {
        EMIT_GPU_TICK_GEN_ERRORS.store(enabled, Ordering::Release);
    }

    /// Return whether this GPU tick packet has no generation errors matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.b_has_errors
    }

    /// Pack 16-byte-aligned per-instance DI RT payloads into `di_instance_data` matching `Init`.
    pub fn pack_di_instance_data(&mut self, payloads: &[(u64, &[u8])]) {
        if payloads.is_empty() {
            self.di_instance_data = None;
            return;
        }
        let mut packed = Vec::new();
        let mut offsets = HashMap::with_capacity(payloads.len());
        for &(proxy_id, bytes) in payloads {
            let aligned = (bytes.len() + 15) & !15;
            let offset = packed.len();
            offsets.insert(proxy_id, offset);
            packed.extend_from_slice(bytes);
            packed.resize(offset + aligned, 0);
        }
        let total = packed.len() as u32;
        self.di_instance_data = Some(FNiagaraComputeDataInterfaceInstanceData {
            per_instance_data_for_rt: packed,
            interface_proxies_to_offsets: offsets,
            per_instance_data_size: total,
            instances: payloads.len() as u32,
        });
    }

    /// Build compute instance dispatches, stage loops, overlap groups, and parameter packets matching `Init`.
    pub fn init(
        &mut self,
        system_instance_id: u64,
        global_curr_prev: (&[u8], &[u8]),
        system_curr_prev: (&[u8], &[u8]),
        owner_curr_prev: (&[u8], &[u8]),
        emitters: &mut [FNiagaraGpuEmitterTickInput],
    ) {
        self.system_instance_id = system_instance_id;
        self.b_has_errors = false;
        self.instances.clear();
        self.external_uniform_buffers_rt.clear();
        self.total_dispatches = 0;
        self.b_has_interpolated_parameters = false;

        let active_count = emitters
            .iter()
            .filter(|e| {
                !e.is_complete && e.is_gpu_sim && e.has_ticked && !e.sim_stage_meta_data.is_empty()
            })
            .count();
        if active_count == 0 {
            return;
        }
        let include_interp = emitters.iter().any(|e| {
            !e.is_complete && e.is_gpu_sim && e.has_ticked && e.has_interpolation_parameters
        });

        self.global_param_data.clear();
        self.global_param_data.extend_from_slice(global_curr_prev.0);
        self.system_param_data.clear();
        self.system_param_data.extend_from_slice(system_curr_prev.0);
        self.owner_param_data.clear();
        self.owner_param_data.extend_from_slice(owner_curr_prev.0);
        if include_interp {
            self.global_param_data.extend_from_slice(global_curr_prev.1);
            self.system_param_data.extend_from_slice(system_curr_prev.1);
            self.owner_param_data.extend_from_slice(owner_curr_prev.1);
        }

        let mut start_new_overlap_group = false;
        for em in emitters.iter_mut() {
            start_new_overlap_group |= em.start_new_overlap_group;
            if em.is_complete
                || !em.is_gpu_sim
                || !em.has_ticked
                || em.sim_stage_meta_data.is_empty()
            {
                continue;
            }
            let mut inst = FNiagaraComputeInstanceData {
                emitter_index: em.emitter_index,
                spawn_info: em.spawn_info,
                has_interpolation_parameters: em.has_interpolation_parameters,
                external_cbuffer_size: em.external_param_curr.len(),
                external_cbuffer_used: em.external_cbuffer_used,
                iteration_data_interface_proxies: em.iteration_di_proxies.clone(),
                sim_stage_meta_data: em.sim_stage_meta_data.clone(),
                b_start_new_overlap_group: start_new_overlap_group,
                ..Default::default()
            };
            start_new_overlap_group = false;

            if em.reset_pending {
                inst.b_reset_data = true;
                em.reset_pending = false;
                em.particle_count_read_fence = em.particle_count_read_fence.wrapping_add(1);
            }
            inst.particle_count_fence = em.particle_count_read_fence;

            inst.emitter_param_data
                .extend_from_slice(&em.emitter_param_curr);
            if include_interp {
                inst.emitter_param_data
                    .extend_from_slice(&em.emitter_param_prev);
            }
            inst.external_param_data
                .extend_from_slice(&em.external_param_curr);
            if em.has_interpolation_parameters {
                inst.external_param_data
                    .extend_from_slice(&em.external_param_prev);
            }
            self.b_has_interpolated_parameters |= em.has_interpolation_parameters;

            for maybe_proxy in &em.data_interface_proxies {
                if let Some(proxy_id) = *maybe_proxy {
                    inst.data_interface_proxies.push(proxy_id);
                } else {
                    self.b_has_errors = true;
                }
            }

            Self::gather_stage_dispatches(
                &em.execution_loops,
                &em.sim_stage_meta_data,
                &em.bound_params,
                &mut inst,
            );
            self.total_dispatches = self.total_dispatches.saturating_add(inst.total_dispatches);
            self.instances.push(inst);
        }
    }

    /// Evaluate execution loops, enabled bindings, iteration counts, and direct dispatch element counts.
    fn gather_stage_dispatches(
        loops: &[FNiagaraSimStageExecutionLoopData],
        stages: &[FSimulationStageMetaData],
        params: &FNiagaraGpuStageParamValues,
        inst: &mut FNiagaraComputeInstanceData,
    ) {
        for loop_data in loops {
            let raw_loops = if loop_data.num_loops_binding.is_empty() {
                loop_data.num_loops
            } else {
                params
                    .int_params
                    .get(&loop_data.num_loops_binding)
                    .copied()
                    .unwrap_or(loop_data.num_loops)
            };
            let num_loops = raw_loops.clamp(0, i32::from(u16::MAX)) as u16;
            for loop_idx in 0..num_loops {
                for stage_idx in loop_data.start_stage_index..=loop_data.end_stage_index {
                    let Some(meta) = stages.get(stage_idx) else {
                        continue;
                    };
                    if !meta.should_run_stage(inst.b_reset_data) {
                        continue;
                    }
                    if !meta.enabled_binding.is_empty()
                        && params.bool_params.get(&meta.enabled_binding) == Some(&false)
                    {
                        continue;
                    }
                    let raw_iters = if meta.num_iterations_binding.is_empty() {
                        meta.num_iterations
                    } else {
                        params
                            .int_params
                            .get(&meta.num_iterations_binding)
                            .copied()
                            .unwrap_or(meta.num_iterations)
                    };
                    let num_iters = raw_iters.clamp(0, i32::from(u16::MAX)) as u16;
                    if num_iters == 0 {
                        continue;
                    }
                    let mut elem_xyz = [1, 1, 1];
                    if meta.iteration_source_type == ENiagaraIterationSource::DirectSet {
                        elem_xyz[0] = if meta.element_count_x_binding.is_empty() {
                            meta.element_count[0]
                        } else {
                            params
                                .int_params
                                .get(&meta.element_count_x_binding)
                                .copied()
                                .unwrap_or(0)
                        };
                        if matches!(
                            meta.gpu_dispatch_type,
                            ENiagaraGpuDispatchType::TwoD | ENiagaraGpuDispatchType::ThreeD
                        ) {
                            elem_xyz[1] = if meta.element_count_y_binding.is_empty() {
                                meta.element_count[1]
                            } else {
                                params
                                    .int_params
                                    .get(&meta.element_count_y_binding)
                                    .copied()
                                    .unwrap_or(0)
                            };
                        }
                        if meta.gpu_dispatch_type == ENiagaraGpuDispatchType::ThreeD {
                            elem_xyz[2] = if meta.element_count_z_binding.is_empty() {
                                meta.element_count[2]
                            } else {
                                params
                                    .int_params
                                    .get(&meta.element_count_z_binding)
                                    .copied()
                                    .unwrap_or(0)
                            };
                        }
                        if elem_xyz[0].min(elem_xyz[1]).min(elem_xyz[2]) <= 0 {
                            continue;
                        }
                    }
                    inst.per_stage_info.push(FPerStageInfo {
                        sim_stage_index: stage_idx as u16,
                        num_iterations: num_iters,
                        loop_index: loop_idx,
                        num_loops,
                        element_count_xyz: elem_xyz,
                    });
                    inst.b_has_multiple_stages = true;
                    inst.total_dispatches =
                        inst.total_dispatches.saturating_add(u32::from(num_iters));
                }
            }
        }
    }

    /// Build external uniform buffers for current and optional previous frames matching `BuildUniformBuffers`.
    pub fn build_uniform_buffers(&mut self) {
        let count = self.instances.len();
        let interp_count = if self.b_has_interpolated_parameters {
            2
        } else {
            1
        };
        self.external_uniform_buffers_rt = vec![None; count * interp_count];
        for (idx, inst) in self.instances.iter().enumerate() {
            let cb_size = inst.external_cbuffer_size;
            if cb_size == 0 {
                continue;
            }
            if inst.external_cbuffer_used[0] && inst.external_param_data.len() >= cb_size {
                self.external_uniform_buffers_rt[idx] = Some(FNiagaraGpuUniformBuffer {
                    bytes: inst.external_param_data[..cb_size].to_vec(),
                    is_single_frame: inst.b_has_multiple_stages,
                });
            }
            if interp_count == 2
                && inst.external_cbuffer_used[1]
                && inst.external_param_data.len() >= cb_size * 2
            {
                self.external_uniform_buffers_rt[count + idx] = Some(FNiagaraGpuUniformBuffer {
                    bytes: inst.external_param_data[cb_size..cb_size * 2].to_vec(),
                    is_single_frame: inst.b_has_multiple_stages,
                });
            }
        }
    }

    /// Retrieve external uniform buffer for `instance_index` (current or previous frame) matching `GetExternalUniformBuffer`.
    pub fn get_external_uniform_buffer(
        &self,
        instance_index: usize,
        b_previous: bool,
    ) -> Option<&FNiagaraGpuUniformBuffer> {
        let buffer_index = instance_index + if b_previous { self.instances.len() } else { 0 };
        self.external_uniform_buffers_rt
            .get(buffer_index)
            .and_then(Option::as_ref)
    }

    /// Release packed tick data and return final per-emitter particle count fences matching `Destroy`.
    pub fn destroy(&mut self) -> Vec<(usize, u32)> {
        let fences = self
            .instances
            .iter()
            .map(|i| (i.emitter_index, i.particle_count_fence))
            .collect();
        self.instances.clear();
        self.external_uniform_buffers_rt.clear();
        self.di_instance_data = None;
        self.total_dispatches = 0;
        fences
    }
}
