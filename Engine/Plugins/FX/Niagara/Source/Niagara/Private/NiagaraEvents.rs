/// Particle event counter stats matching `STAT_NiagaraNumDeathEvents` / `STAT_NiagaraNumSpawnEvents`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraEventCounterStats {
    pub num_death_events: u32,
    pub num_spawn_events: u32,
}

/// Event receiver action matching UE `UNiagaraEventReceiverEmitterAction_SpawnParticles`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraEventReceiverEmitterActionSpawnParticles {
    pub num_particles: u32,
    pub source_event_generator: String,
    pub source_emitter: String,
}

impl UNiagaraEventReceiverEmitterActionSpawnParticles {
    /// Compute burst count (`prev_num_instances * num_particles`) when executing spawn action (`PerformAction`).
    pub fn compute_spawn_burst(&self, prev_event_instances: u32) -> u32 {
        prev_event_instances.saturating_mul(self.num_particles)
    }
}
