use hashbrown::HashMap;

/// Collision trace provider matching UE `ENDICollisionQueryAsyncGpuTraceProvider::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDICollisionQueryAsyncGpuTraceProvider {
    #[default]
    Default,
    HWRT,
    GSDF,
    None,
}

/// Function signature upgrade version for `UNiagaraDataInterfaceAsyncGpuTrace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FNiagaraAsyncGpuTraceDIFunctionVersion {
    InitialVersion = 0,
    AddOptionalExecution = 1,
}

impl FNiagaraAsyncGpuTraceDIFunctionVersion {
    /// Latest function signature version.
    pub const LATEST: Self = Self::AddOptionalExecution;
}

/// Runtime capability flags and provider priority list matching `UNiagaraSettings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraAsyncGpuTraceProviderCapabilities {
    pub hw_ray_tracing_enabled: bool,
    pub global_distance_field_enabled: bool,
    pub provider_priority: Vec<ENDICollisionQueryAsyncGpuTraceProvider>,
}

impl Default for FNiagaraAsyncGpuTraceProviderCapabilities {
    /// Construct default capabilities with HWRT preferred over GSDF.
    fn default() -> Self {
        Self {
            hw_ray_tracing_enabled: true,
            global_distance_field_enabled: true,
            provider_priority: vec![
                ENDICollisionQueryAsyncGpuTraceProvider::HWRT,
                ENDICollisionQueryAsyncGpuTraceProvider::GSDF,
            ],
        }
    }
}

impl FNiagaraAsyncGpuTraceProviderCapabilities {
    /// Resolve `requested` provider to the first supported concrete provider, or `None`.
    pub fn resolve_supported_type(
        &self,
        requested: ENDICollisionQueryAsyncGpuTraceProvider,
    ) -> ENDICollisionQueryAsyncGpuTraceProvider {
        match requested {
            ENDICollisionQueryAsyncGpuTraceProvider::None => {
                ENDICollisionQueryAsyncGpuTraceProvider::None
            }
            ENDICollisionQueryAsyncGpuTraceProvider::HWRT => {
                if self.hw_ray_tracing_enabled {
                    ENDICollisionQueryAsyncGpuTraceProvider::HWRT
                } else {
                    ENDICollisionQueryAsyncGpuTraceProvider::None
                }
            }
            ENDICollisionQueryAsyncGpuTraceProvider::GSDF => {
                if self.global_distance_field_enabled {
                    ENDICollisionQueryAsyncGpuTraceProvider::GSDF
                } else {
                    ENDICollisionQueryAsyncGpuTraceProvider::None
                }
            }
            ENDICollisionQueryAsyncGpuTraceProvider::Default => {
                for &candidate in &self.provider_priority {
                    let resolved = self.resolve_supported_type(candidate);
                    if resolved != ENDICollisionQueryAsyncGpuTraceProvider::None {
                        return resolved;
                    }
                }
                ENDICollisionQueryAsyncGpuTraceProvider::None
            }
        }
    }

    /// Return editor feedback warnings when an explicit trace provider is disabled.
    pub fn collect_warnings(
        &self,
        provider: ENDICollisionQueryAsyncGpuTraceProvider,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        if provider == ENDICollisionQueryAsyncGpuTraceProvider::HWRT && !self.hw_ray_tracing_enabled
        {
            warnings.push("Hardware raytracing is currently disabled".to_string());
        }
        if provider == ENDICollisionQueryAsyncGpuTraceProvider::GSDF
            && !self.global_distance_field_enabled
        {
            warnings.push("Distance field tracing is currently disabled".to_string());
        }
        warnings
    }
}

/// Single enqueued async GPU ray trace request matching `FNiagaraAsyncGpuTrace`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraAsyncGpuTraceRequest {
    pub origin: [f32; 3],
    pub max_distance: f32,
    pub direction: [f32; 3],
    pub collision_group: i32,
}

impl FNiagaraAsyncGpuTraceRequest {
    /// Build a normalized ray request from world-space start and end positions.
    pub fn from_world_segment(start: [f32; 3], end: [f32; 3], collision_group: i32) -> Self {
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let dz = end[2] - start[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        let direction = if dist > 1.0e-6 {
            [dx / dist, dy / dist, dz / dist]
        } else {
            [0.0, 0.0, 0.0]
        };
        Self {
            origin: start,
            max_distance: dist,
            direction,
            collision_group,
        }
    }
}

/// Async GPU trace hit result matching `FNiagaraAsyncGpuTraceResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraAsyncGpuTraceResult {
    pub hit_distance: f32,
    pub hit_position: [f32; 3],
    pub hit_normal: [f32; 3],
    pub collision_group: i32,
    pub b_valid: bool,
}

/// Shader parameter binding summary matching `NDIAsyncGpuTraceLocal::FShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraAsyncGpuTraceShaderParameters {
    pub max_ray_trace_count: u32,
    pub ray_requests_offset: u32,
    pub intersection_results_offset: u32,
    pub ray_trace_counts_offset: u32,
}

/// Per-instance render-thread trace budget matching `FNiagaraDataInterfaceProxyAsyncGpuTrace::FInstanceData`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FAsyncGpuTraceInstanceDataRT {
    pub max_traces_per_particle: i32,
    pub max_retraces: u32,
    pub provider_type: ENDICollisionQueryAsyncGpuTraceProvider,
}

/// Per-dispatch 1-frame-latent request and result buffers matching `FNiagaraAsyncGpuTraceDispatchInfo`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraAsyncGpuTraceDispatchInfo {
    pub max_traces: u32,
    pub max_retraces: u32,
    pub provider: ENDICollisionQueryAsyncGpuTraceProvider,
    pub trace_requests: Vec<Option<FNiagaraAsyncGpuTraceRequest>>,
    pub trace_count: u32,
    pub last_frame_results: Vec<FNiagaraAsyncGpuTraceResult>,
}

impl FNiagaraAsyncGpuTraceDispatchInfo {
    /// Allocate request slots for the current stage dispatch while retaining previous frame results.
    pub fn prepare_for_stage(
        &mut self,
        max_traces: u32,
        max_retraces: u32,
        provider: ENDICollisionQueryAsyncGpuTraceProvider,
    ) {
        self.max_traces = max_traces;
        self.max_retraces = max_retraces;
        self.provider = provider;
        self.trace_requests.clear();
        self.trace_requests.resize(max_traces as usize, None);
        self.trace_count = 0;
    }

    /// Reserve `count` contiguous query slots matching `ReserveAsyncRayTraceGpu`.
    pub fn reserve_async_ray_trace(&mut self, execute: bool, count: i32) -> (i32, bool) {
        if !execute || count <= 0 {
            return (-1, false);
        }
        let needed = count as u32;
        if self.trace_count.saturating_add(needed) > self.max_traces {
            return (-1, false);
        }
        let first_id = self.trace_count as i32;
        self.trace_count += needed;
        (first_id, true)
    }

    /// Write a ray trace request into an already-reserved slot matching `IssueAsyncRayTraceGpu`.
    pub fn issue_async_ray_trace(
        &mut self,
        execute: bool,
        query_id: i32,
        start: [f32; 3],
        end: [f32; 3],
        collision_group: i32,
    ) -> bool {
        if !execute || query_id < 0 {
            return false;
        }
        let idx = query_id as usize;
        if idx >= self.trace_requests.len() {
            return false;
        }
        self.trace_requests[idx] = Some(FNiagaraAsyncGpuTraceRequest::from_world_segment(
            start,
            end,
            collision_group,
        ));
        true
    }

    /// Reserve one slot and immediately enqueue a ray trace matching `CreateAsyncRayTraceGpu`.
    pub fn create_async_ray_trace(
        &mut self,
        execute: bool,
        start: [f32; 3],
        end: [f32; 3],
        collision_group: i32,
    ) -> (i32, bool) {
        let (query_id, reserved) = self.reserve_async_ray_trace(execute, 1);
        if !reserved {
            return (-1, false);
        }
        let issued = self.issue_async_ray_trace(true, query_id, start, end, collision_group);
        (query_id, issued)
    }

    /// Read a result produced during the previous frame matching `ReadAsyncRayTraceGpu`.
    pub fn read_async_ray_trace(
        &self,
        execute: bool,
        previous_frame_query_id: i32,
    ) -> FNiagaraAsyncGpuTraceResult {
        if !execute || previous_frame_query_id < 0 {
            return FNiagaraAsyncGpuTraceResult::default();
        }
        self.last_frame_results
            .get(previous_frame_query_id as usize)
            .copied()
            .unwrap_or_default()
    }

    /// Resolve all queued traces with collision-group retrace support and promote them to `last_frame_results`.
    pub fn resolve_frame<F>(&mut self, mut trace_scene: F)
    where
        F: FnMut(FNiagaraAsyncGpuTraceRequest) -> Option<FNiagaraAsyncGpuTraceResult>,
    {
        let mut results = vec![FNiagaraAsyncGpuTraceResult::default(); self.trace_requests.len()];
        for (slot, maybe_req) in self.trace_requests.iter().enumerate() {
            let Some(mut req) = *maybe_req else {
                continue;
            };
            let mut accumulated_dist = 0.0f32;
            let max_attempts = self.max_retraces.saturating_add(1);
            for _ in 0..max_attempts {
                let Some(hit) = trace_scene(req) else {
                    break;
                };
                if !hit.b_valid {
                    break;
                }
                if req.collision_group >= 0 && hit.collision_group == req.collision_group {
                    let advance = hit.hit_distance + 1.0e-3;
                    if advance >= req.max_distance {
                        break;
                    }
                    accumulated_dist += advance;
                    req.origin = [
                        req.origin[0] + req.direction[0] * advance,
                        req.origin[1] + req.direction[1] * advance,
                        req.origin[2] + req.direction[2] * advance,
                    ];
                    req.max_distance -= advance;
                    continue;
                }
                results[slot] = FNiagaraAsyncGpuTraceResult {
                    hit_distance: accumulated_dist + hit.hit_distance,
                    hit_position: hit.hit_position,
                    hit_normal: hit.hit_normal,
                    collision_group: hit.collision_group,
                    b_valid: true,
                };
                break;
            }
        }
        self.last_frame_results = results;
        self.trace_requests.fill(None);
        self.trace_count = 0;
    }
}

/// Render-thread proxy accumulating stage ray trace budgets matching `FNiagaraDataInterfaceProxyAsyncGpuTrace`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxyAsyncGpuTrace {
    pub system_instances_to_proxy_data_rt: HashMap<u64, FAsyncGpuTraceInstanceDataRT>,
    pub pending_stage_requests: u32,
    pub pending_max_retraces: u32,
    pub pending_provider: ENDICollisionQueryAsyncGpuTraceProvider,
    pub dispatch: FNiagaraAsyncGpuTraceDispatchInfo,
    pub is_dummy_dispatch: bool,
}

impl FNiagaraDataInterfaceProxyAsyncGpuTrace {
    /// Accumulate ray trace budget for one simulation stage dispatch matching `PreStage`.
    pub fn pre_stage(&mut self, system_instance_id: u64, destination_num_instances: u32) {
        if let Some(inst) = self
            .system_instances_to_proxy_data_rt
            .get(&system_instance_id)
            && inst.max_traces_per_particle > 0
        {
            let reqs =
                (inst.max_traces_per_particle as u32).saturating_mul(destination_num_instances);
            self.pending_stage_requests = self.pending_stage_requests.saturating_add(reqs);
            self.pending_max_retraces = self.pending_max_retraces.max(inst.max_retraces);
            self.pending_provider = inst.provider_type;
        }
    }

    /// Finalize pre-stage allocation into either a live or dummy dispatch matching `FinalizePreStage`.
    pub fn finalize_pre_stage(&mut self) {
        if !self.system_instances_to_proxy_data_rt.is_empty() && self.pending_stage_requests > 0 {
            self.dispatch.prepare_for_stage(
                self.pending_stage_requests,
                self.pending_max_retraces,
                self.pending_provider,
            );
            self.is_dummy_dispatch = false;
        } else {
            self.dispatch
                .prepare_for_stage(0, 0, ENDICollisionQueryAsyncGpuTraceProvider::None);
            self.is_dummy_dispatch = true;
        }
        self.pending_stage_requests = 0;
        self.pending_max_retraces = 0;
    }
}

/// Latent 1-frame-delayed GPU scene trace data interface matching `UNiagaraDataInterfaceAsyncGpuTrace`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceAsyncGpuTrace {
    pub max_traces_per_particle: i32,
    pub max_retraces: i32,
    pub trace_provider: ENDICollisionQueryAsyncGpuTraceProvider,
    pub proxy: FNiagaraDataInterfaceProxyAsyncGpuTrace,
}

impl Default for UNiagaraDataInterfaceAsyncGpuTrace {
    /// Construct with UE default values (`max_traces_per_particle = 1`, `max_retraces = 0`, `Default`).
    fn default() -> Self {
        Self {
            max_traces_per_particle: 1,
            max_retraces: 0,
            trace_provider: ENDICollisionQueryAsyncGpuTraceProvider::Default,
            proxy: FNiagaraDataInterfaceProxyAsyncGpuTrace::default(),
        }
    }
}

impl UNiagaraDataInterfaceAsyncGpuTrace {
    /// Supported GPU function names exposed by `UNiagaraDataInterfaceAsyncGpuTrace`.
    pub const GPU_FUNCTIONS: [&'static str; 4] = [
        "IssueAsyncRayTraceGpu",
        "CreateAsyncRayTraceGpu",
        "ReserveAsyncRayTraceGpu",
        "ReadAsyncRayTraceGpu",
    ];

    /// Return true only for GPU compute simulation targets matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self, is_gpu_compute_sim: bool) -> bool {
        is_gpu_compute_sim
    }

    /// Return true when `function_name` is a recognized async GPU trace HLSL function.
    pub fn supports_gpu_function(function_name: &str) -> bool {
        Self::GPU_FUNCTIONS.contains(&function_name)
    }

    /// Return true if global distance field data is required for the resolved provider.
    pub fn requires_global_distance_field(
        &self,
        caps: &FNiagaraAsyncGpuTraceProviderCapabilities,
    ) -> bool {
        caps.resolve_supported_type(self.trace_provider)
            == ENDICollisionQueryAsyncGpuTraceProvider::GSDF
    }

    /// Return true if the ray tracing scene is required for the resolved provider.
    pub fn requires_ray_tracing_scene(
        &self,
        caps: &FNiagaraAsyncGpuTraceProviderCapabilities,
    ) -> bool {
        caps.resolve_supported_type(self.trace_provider)
            == ENDICollisionQueryAsyncGpuTraceProvider::HWRT
    }

    /// Initialize per-instance state and register render-thread trace budget matching `InitPerInstanceData`.
    pub fn init_per_instance_data(
        &mut self,
        system_instance_id: u64,
        gpu_functions_used: &[&str],
        caps: &FNiagaraAsyncGpuTraceProviderCapabilities,
    ) -> bool {
        if self.trace_provider == ENDICollisionQueryAsyncGpuTraceProvider::None {
            return true;
        }
        let requires_traces = gpu_functions_used
            .iter()
            .any(|name| Self::supports_gpu_function(name));
        let resolved = caps.resolve_supported_type(self.trace_provider);
        if resolved == ENDICollisionQueryAsyncGpuTraceProvider::None {
            return false;
        }
        if requires_traces && self.max_traces_per_particle > 0 {
            self.proxy.system_instances_to_proxy_data_rt.insert(
                system_instance_id,
                FAsyncGpuTraceInstanceDataRT {
                    max_traces_per_particle: self.max_traces_per_particle,
                    max_retraces: self.max_retraces.max(0) as u32,
                    provider_type: resolved,
                },
            );
        }
        true
    }

    /// Remove render-thread proxy entry matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.proxy
            .system_instances_to_proxy_data_rt
            .remove(&system_instance_id);
    }

    /// Push updated trace budget and provider settings to all active render-thread instances.
    pub fn push_to_render_thread(&mut self, caps: &FNiagaraAsyncGpuTraceProviderCapabilities) {
        let resolved = caps.resolve_supported_type(self.trace_provider);
        if self.max_traces_per_particle <= 0 {
            self.proxy.system_instances_to_proxy_data_rt.clear();
            return;
        }
        for inst in self.proxy.system_instances_to_proxy_data_rt.values_mut() {
            inst.max_traces_per_particle = self.max_traces_per_particle;
            inst.max_retraces = self.max_retraces.max(0) as u32;
            inst.provider_type = resolved;
        }
    }

    /// Build shader parameters for `system_instance_id` matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        system_instance_id: u64,
        any_resource_bound: bool,
    ) -> FNiagaraAsyncGpuTraceShaderParameters {
        if !any_resource_bound {
            return FNiagaraAsyncGpuTraceShaderParameters::default();
        }
        let has_active = self
            .proxy
            .system_instances_to_proxy_data_rt
            .get(&system_instance_id)
            .is_some_and(|d| d.max_traces_per_particle > 0);
        FNiagaraAsyncGpuTraceShaderParameters {
            max_ray_trace_count: if has_active {
                self.proxy.dispatch.max_traces
            } else {
                0
            },
            ray_requests_offset: 0,
            intersection_results_offset: 0,
            ray_trace_counts_offset: 0,
        }
    }

    /// Compare configuration equality matching `UNiagaraDataInterfaceAsyncGpuTrace::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.max_traces_per_particle == other.max_traces_per_particle
            && self.max_retraces == other.max_retraces
            && self.trace_provider == other.trace_provider
    }

    /// Copy configuration properties to `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.max_traces_per_particle = self.max_traces_per_particle;
        destination.max_retraces = self.max_retraces;
        destination.trace_provider = self.trace_provider;
    }

    /// Upgrade legacy function signature version to `LatestVersion` matching `UpgradeFunctionCall`.
    pub fn upgrade_function_version(function_name: &str, version: &mut u32) -> bool {
        if *version < FNiagaraAsyncGpuTraceDIFunctionVersion::LATEST as u32
            && Self::supports_gpu_function(function_name)
        {
            *version = FNiagaraAsyncGpuTraceDIFunctionVersion::LATEST as u32;
            return true;
        }
        false
    }
}
