/// Format `"[ActorLabelOrName.]ComponentName,SystemNameOrNullptr"` matching `NiagaraInsightsPrivate::BuildComponentName`.
pub fn build_component_name(
    actor_label: Option<&str>,
    actor_name: Option<&str>,
    component_name: &str,
    system_name: Option<&str>,
) -> String {
    let mut out = String::new();
    if let Some(label) = actor_label.filter(|s| !s.is_empty()) {
        out.push_str(label);
        out.push('.');
    } else if let Some(name) = actor_name.filter(|s| !s.is_empty()) {
        out.push_str(name);
        out.push('.');
    }
    out.push_str(component_name);
    out.push(',');
    out.push_str(system_name.unwrap_or("nullptr"));
    out
}

/// Game-thread system performance trace record matching `NiagaraTrace::SystemPerformance_GT`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraTraceSystemPerfGT {
    pub event_time: u64,
    pub system_name: String,
    pub num_instances: u64,
    pub tick_game_thread_cycles: u64,
    pub tick_concurrent_cycles: u64,
    pub finalize_cycles: u64,
    pub end_of_frame_cycles: u64,
    pub activation_cycles: u64,
    pub wait_cycles: u64,
    pub memory_bytes: u64,
}

/// Render-thread and GPU performance trace record matching `NiagaraTrace::SystemPerformance_RT`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraTraceSystemPerfRT {
    pub event_time: u64,
    pub system_name: String,
    pub num_instances: u64,
    pub render_update_cycles: u64,
    pub get_dynamic_mesh_elements_cycles: u64,
    pub gpu_num_instances: u64,
    pub gpu_total_microseconds: u64,
}

/// Structured trace event union matching all `UE_TRACE_EVENT_BEGIN(NiagaraTrace, ...)` events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ENiagaraTraceEvent {
    SystemPerformanceGT(FNiagaraTraceSystemPerfGT),
    SystemPerformanceRT(FNiagaraTraceSystemPerfRT),
    ComponentActivate {
        event_time: u64,
        component_name: String,
        reset: bool,
        is_scalability_cull: bool,
        awaiting_activation_due_to_not_ready: bool,
        solo_reasons: u16,
        solo: bool,
    },
    ComponentDeactivate {
        event_time: u64,
        component_name: String,
        immediate: bool,
        is_scalability_cull: bool,
    },
    ComponentComplete {
        event_time: u64,
        component_name: String,
        external_completion: bool,
    },
    SoloModeChanged {
        event_time: u64,
        component_name: String,
        solo_reasons: u16,
        solo: bool,
    },
    DataChannelPublish {
        event_time: u64,
        source_name: String,
        gpu_request: bool,
        visible_to_game: bool,
        visible_to_cpu_sims: bool,
        visible_to_gpu_sims: bool,
        num_instances: u32,
        num_instances_allocated: u32,
    },
    DataChannelWrite {
        event_time: u64,
        data_channel_name: String,
        source_name: String,
        num_instances: i32,
        visible_to_game: bool,
        visible_to_cpu: bool,
        visible_to_gpu: bool,
    },
}

/// Component identity snapshot passed to `FNiagaraInsights` notification helpers.
#[derive(Clone, Copy, Debug)]
pub struct FNiagaraTraceComponentInfo<'a> {
    pub actor_label: Option<&'a str>,
    pub actor_name: Option<&'a str>,
    pub component_name: &'a str,
    pub system_name: Option<&'a str>,
    pub solo_reasons: u16,
    pub is_solo: bool,
}

/// Niagara Unreal Insights trace channel and recorder matching UE `FNiagaraInsights`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraInsights {
    pub channel_active: bool,
    pub stats_listener_registered: bool,
    pub next_event_time: u64,
    pub events: Vec<ENiagaraTraceEvent>,
}

impl FNiagaraInsights {
    /// Synchronize the perf stats listener registration with channel active state matching `Update`.
    pub fn update(&mut self) {
        self.stats_listener_registered = self.channel_active;
    }

    /// Return whether `NiagaraChannel` tracing is active matching `IsChannelActive`.
    pub fn is_channel_active(&self) -> bool {
        self.channel_active
    }

    /// Emit `ComponentActivate` event when channel is active matching `NotifyComponentActivate`.
    pub fn notify_component_activate(
        &mut self,
        comp: &FNiagaraTraceComponentInfo<'_>,
        reset: bool,
        is_scalability_cull: bool,
        awaiting_activation_due_to_not_ready: bool,
    ) {
        if !self.channel_active {
            return;
        }
        let event_time = self.next_timestamp();
        self.events.push(ENiagaraTraceEvent::ComponentActivate {
            event_time,
            component_name: build_component_name(
                comp.actor_label,
                comp.actor_name,
                comp.component_name,
                comp.system_name,
            ),
            reset,
            is_scalability_cull,
            awaiting_activation_due_to_not_ready,
            solo_reasons: comp.solo_reasons,
            solo: comp.is_solo,
        });
    }

    /// Emit `ComponentDeactivate` event when channel is active matching `NotifyComponentDeactivate`.
    pub fn notify_component_deactivate(
        &mut self,
        comp: &FNiagaraTraceComponentInfo<'_>,
        immediate: bool,
        is_scalability_cull: bool,
    ) {
        if !self.channel_active {
            return;
        }
        let event_time = self.next_timestamp();
        self.events.push(ENiagaraTraceEvent::ComponentDeactivate {
            event_time,
            component_name: build_component_name(
                comp.actor_label,
                comp.actor_name,
                comp.component_name,
                comp.system_name,
            ),
            immediate,
            is_scalability_cull,
        });
    }

    /// Emit `ComponentComplete` event when channel is active matching `NotifyComponentComplete`.
    pub fn notify_component_complete(
        &mut self,
        comp: &FNiagaraTraceComponentInfo<'_>,
        external_completion: bool,
    ) {
        if !self.channel_active {
            return;
        }
        let event_time = self.next_timestamp();
        self.events.push(ENiagaraTraceEvent::ComponentComplete {
            event_time,
            component_name: build_component_name(
                comp.actor_label,
                comp.actor_name,
                comp.component_name,
                comp.system_name,
            ),
            external_completion,
        });
    }

    /// Emit `SoloModeChanged` for active simulated components matching `NotifySoloModeChanged`.
    pub fn notify_solo_mode_changed(
        &mut self,
        comp: Option<&FNiagaraTraceComponentInfo<'_>>,
        is_complete: bool,
        has_valid_simulation: bool,
        solo: bool,
    ) {
        if !self.channel_active || is_complete || !has_valid_simulation {
            return;
        }
        let Some(comp) = comp else {
            return;
        };
        let event_time = self.next_timestamp();
        self.events.push(ENiagaraTraceEvent::SoloModeChanged {
            event_time,
            component_name: build_component_name(
                comp.actor_label,
                comp.actor_name,
                comp.component_name,
                comp.system_name,
            ),
            solo_reasons: comp.solo_reasons,
            solo,
        });
    }

    /// Emit `DataChannelPublish` event matching `NotifyDataChannelPublish`.
    #[allow(clippy::too_many_arguments)]
    pub fn notify_data_channel_publish(
        &mut self,
        source_name: &str,
        gpu_request: bool,
        visible_to_game: bool,
        visible_to_cpu_sims: bool,
        visible_to_gpu_sims: bool,
        num_instances: u32,
        num_instances_allocated: u32,
    ) {
        if !self.channel_active {
            return;
        }
        let event_time = self.next_timestamp();
        self.events.push(ENiagaraTraceEvent::DataChannelPublish {
            event_time,
            source_name: source_name.to_string(),
            gpu_request,
            visible_to_game,
            visible_to_cpu_sims,
            visible_to_gpu_sims,
            num_instances,
            num_instances_allocated,
        });
    }

    /// Emit `DataChannelWrite` event matching `NotifyDataChannelWrite`.
    pub fn notify_data_channel_write(
        &mut self,
        data_channel_name: Option<&str>,
        source_name: Option<&str>,
        count: i32,
        visible_to_game: bool,
        visible_to_cpu: bool,
        visible_to_gpu: bool,
    ) {
        if !self.channel_active {
            return;
        }
        let event_time = self.next_timestamp();
        self.events.push(ENiagaraTraceEvent::DataChannelWrite {
            event_time,
            data_channel_name: data_channel_name.unwrap_or("").to_string(),
            source_name: source_name.unwrap_or("").to_string(),
            num_instances: count,
            visible_to_game,
            visible_to_cpu,
            visible_to_gpu,
        });
    }

    /// Record a GT performance sample when `num_instances > 0`.
    pub fn record_system_perf_gt(&mut self, mut sample: FNiagaraTraceSystemPerfGT) {
        if self.channel_active && sample.num_instances > 0 {
            sample.event_time = self.next_timestamp();
            self.events
                .push(ENiagaraTraceEvent::SystemPerformanceGT(sample));
        }
    }

    /// Record an RT/GPU performance sample when `num_instances > 0`.
    pub fn record_system_perf_rt(&mut self, mut sample: FNiagaraTraceSystemPerfRT) {
        if self.channel_active && sample.num_instances > 0 {
            sample.event_time = self.next_timestamp();
            self.events
                .push(ENiagaraTraceEvent::SystemPerformanceRT(sample));
        }
    }

    /// Advance and return a monotonically increasing trace timestamp.
    fn next_timestamp(&mut self) -> u64 {
        self.next_event_time += 1;
        self.next_event_time
    }
}
