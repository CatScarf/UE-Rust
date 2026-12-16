/// Built-in collision event name.
pub const NIAGARA_BUILTIN_EVENTNAME_COLLISION: &str = "NiagaraSystem_Collision";

/// Built-in spawn event name.
pub const NIAGARA_BUILTIN_EVENTNAME_SPAWN: &str = "Spawn";

/// Built-in death event name.
pub const NIAGARA_BUILTIN_EVENTNAME_DEATH: &str = "Death";

/// Collision event payload fields.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraCollisionEventPayload {
    pub collision_pos: [f32; 3],
    pub collision_normal: [f32; 3],
    pub collision_velocity: [f32; 3],
    pub particle_index: i32,
    pub physical_material_index: i32,
}

/// Base event-receiver emitter action.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraEventReceiverEmitterAction;

impl UNiagaraEventReceiverEmitterAction {
    /// Perform the receiver action; the base action does nothing.
    pub fn perform_action(&mut self) {}
}

/// Event-receiver action that spawns particles for received events.
#[allow(non_camel_case_types)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraEventReceiverEmitterAction_SpawnParticles {
    pub num_particles: u32,
}

impl UNiagaraEventReceiverEmitterAction_SpawnParticles {
    /// Perform the spawn action; upstream currently leaves this body disabled.
    pub fn perform_action(&mut self) {}
}
