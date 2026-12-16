/// Execution state for a stateless emitter matching UE `ENiagaraExecutionState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraStatelessExecutionState {
    #[default]
    Active,
    Inactive,
    InactiveClear,
    Complete,
    Disabled,
}

/// Single runtime spawn burst or continuous rate interval (`FNiagaraStatelessRuntimeSpawnInfo`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraStatelessRuntimeSpawnInfo {
    pub unique_offset: u32,
    pub spawn_time_start: f32,
    pub spawn_time_end: f32,
    pub rate: f32,
    pub amount: u32,
    pub b_is_burst: bool,
}

impl FNiagaraStatelessRuntimeSpawnInfo {
    /// Return number of particles spawned by this interval that are alive at `age` given `max_lifetime`.
    pub fn live_particle_count(&self, age: f32, max_lifetime: f32) -> u32 {
        if age < self.spawn_time_start {
            return 0;
        }
        let expire_time = self.spawn_time_end + max_lifetime.max(0.0);
        if age >= expire_time {
            return 0;
        }
        if self.b_is_burst {
            self.amount
        } else {
            let active_start = self.spawn_time_start.max(age - max_lifetime.max(0.0));
            let active_end = self.spawn_time_end.min(age);
            if active_end <= active_start {
                0
            } else {
                (((active_end - active_start) * self.rate.max(0.0)).ceil() as u32).min(self.amount)
            }
        }
    }
}

/// Spawn rate configuration for stateless continuous emission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FStatelessSpawnRateSpec {
    pub rate_per_second: f32,
    pub probability: f32,
}

/// Burst spawn configuration for stateless emission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FStatelessBurstSpec {
    pub spawn_time: f32,
    pub count: u32,
}

/// Static configuration driving `FNiagaraStatelessEmitterInstance`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraStatelessEmitterConfig {
    pub loop_duration: f32,
    pub loop_delay: f32,
    pub max_loop_count: i32, // 0 = infinite
    pub max_particle_lifetime: f32,
    pub bursts: Vec<FStatelessBurstSpec>,
    pub spawn_rates: Vec<FStatelessSpawnRateSpec>,
}

impl Default for FNiagaraStatelessEmitterConfig {
    /// Construct a default looping stateless emitter configuration.
    fn default() -> Self {
        Self {
            loop_duration: 1.0,
            loop_delay: 0.0,
            max_loop_count: 1,
            max_particle_lifetime: 1.0,
            bursts: Vec::new(),
            spawn_rates: Vec::new(),
        }
    }
}

/// Stateless Niagara particle emitter runtime matching UE 6 `FNiagaraStatelessEmitterInstance`.
#[derive(Clone, Debug)]
pub struct FNiagaraStatelessEmitterInstance {
    pub config: FNiagaraStatelessEmitterConfig,
    pub random_seed: i32,
    pub age: f32,
    pub unique_index_offset: u32,
    pub spawn_infos: Vec<FNiagaraStatelessRuntimeSpawnInfo>,
    pub execution_state: ENiagaraStatelessExecutionState,
    pub loop_count: i32,
    pub current_loop_age_start: f32,
    pub current_loop_age_end: f32,
    pub b_emitter_enabled: bool,
}

impl FNiagaraStatelessEmitterInstance {
    /// Construct a new stateless emitter instance with deterministic `random_seed`.
    pub fn new(config: FNiagaraStatelessEmitterConfig, random_seed: i32) -> Self {
        let mut inst = Self {
            config,
            random_seed,
            age: 0.0,
            unique_index_offset: 0,
            spawn_infos: Vec::new(),
            execution_state: ENiagaraStatelessExecutionState::Active,
            loop_count: 0,
            current_loop_age_start: 0.0,
            current_loop_age_end: 0.0,
            b_emitter_enabled: true,
        };
        inst.init();
        inst
    }

    /// Initialize loop timing and first loop spawn infos.
    pub fn init(&mut self) {
        self.age = 0.0;
        self.loop_count = 0;
        self.unique_index_offset = 0;
        self.spawn_infos.clear();
        self.execution_state = if self.b_emitter_enabled {
            ENiagaraStatelessExecutionState::Active
        } else {
            ENiagaraStatelessExecutionState::Disabled
        };
        self.current_loop_age_start = self.config.loop_delay.max(0.0);
        self.current_loop_age_end =
            self.current_loop_age_start + self.config.loop_duration.max(1e-4);
        if self.execution_state == ENiagaraStatelessExecutionState::Active {
            self.init_spawn_infos_for_loop(self.current_loop_age_start, self.current_loop_age_end);
        }
    }

    /// Reset simulation state, optionally clearing all live spawn infos.
    pub fn reset_simulation(&mut self, b_kill_existing: bool) {
        if b_kill_existing {
            self.spawn_infos.clear();
        }
        self.init();
    }

    /// Enable or disable this emitter.
    pub fn set_emitter_enable(&mut self, b_enable: bool) {
        self.b_emitter_enabled = b_enable;
        if !b_enable {
            self.execution_state = ENiagaraStatelessExecutionState::Disabled;
            self.spawn_infos.clear();
        } else if self.execution_state == ENiagaraStatelessExecutionState::Disabled {
            self.init();
        }
    }

    /// Populate burst and continuous-rate spawn infos for `[loop_start, loop_end]`.
    fn init_spawn_infos_for_loop(&mut self, loop_start: f32, loop_end: f32) {
        let duration = (loop_end - loop_start).max(0.0);
        for burst in &self.config.bursts {
            if burst.count == 0 {
                continue;
            }
            let t = loop_start + burst.spawn_time.clamp(0.0, duration);
            self.spawn_infos.push(FNiagaraStatelessRuntimeSpawnInfo {
                unique_offset: self.unique_index_offset,
                spawn_time_start: t,
                spawn_time_end: t,
                rate: 0.0,
                amount: burst.count,
                b_is_burst: true,
            });
            self.unique_index_offset = self.unique_index_offset.wrapping_add(burst.count);
        }
        for sr in &self.config.spawn_rates {
            let eff_rate = sr.rate_per_second.max(0.0) * sr.probability.clamp(0.0, 1.0);
            let amount = (eff_rate * duration).floor() as u32;
            if amount == 0 {
                continue;
            }
            self.spawn_infos.push(FNiagaraStatelessRuntimeSpawnInfo {
                unique_offset: self.unique_index_offset,
                spawn_time_start: loop_start,
                spawn_time_end: loop_end,
                rate: eff_rate,
                amount,
                b_is_burst: false,
            });
            self.unique_index_offset = self.unique_index_offset.wrapping_add(amount);
        }
    }

    /// Remove spawn intervals whose particles have all expired past `max_particle_lifetime`.
    fn crop_expired_spawn_infos(&mut self) {
        let max_life = self.config.max_particle_lifetime.max(0.0);
        let age = self.age;
        self.spawn_infos
            .retain(|info| age < info.spawn_time_end + max_life);
    }

    /// Advance the stateless emitter by `delta_seconds`, handling loop rollover and completion.
    pub fn tick(&mut self, delta_seconds: f32) {
        if matches!(
            self.execution_state,
            ENiagaraStatelessExecutionState::Complete | ENiagaraStatelessExecutionState::Disabled
        ) {
            return;
        }
        self.age += delta_seconds.max(0.0);

        while self.execution_state == ENiagaraStatelessExecutionState::Active
            && self.age >= self.current_loop_age_end
        {
            self.loop_count += 1;
            if self.config.max_loop_count > 0 && self.loop_count >= self.config.max_loop_count {
                self.execution_state = ENiagaraStatelessExecutionState::Inactive;
                break;
            }
            self.current_loop_age_start =
                self.current_loop_age_end + self.config.loop_delay.max(0.0);
            self.current_loop_age_end =
                self.current_loop_age_start + self.config.loop_duration.max(1e-4);
            self.init_spawn_infos_for_loop(self.current_loop_age_start, self.current_loop_age_end);
        }

        self.crop_expired_spawn_infos();
        if self.execution_state == ENiagaraStatelessExecutionState::Inactive
            && self.get_num_particles() == 0
        {
            self.execution_state = ENiagaraStatelessExecutionState::Complete;
        }
    }

    /// Compute total currently alive particles across all active spawn intervals.
    pub fn get_num_particles(&self) -> u32 {
        let max_life = self.config.max_particle_lifetime;
        self.spawn_infos.iter().fold(0u32, |acc, info| {
            acc.saturating_add(info.live_particle_count(self.age, max_life))
        })
    }

    /// Force or query completion status, returning `true` when complete.
    pub fn handle_completion(&mut self, b_force: bool) -> bool {
        if b_force {
            self.spawn_infos.clear();
            self.execution_state = ENiagaraStatelessExecutionState::Complete;
            return true;
        }
        self.execution_state == ENiagaraStatelessExecutionState::Complete
    }
}
