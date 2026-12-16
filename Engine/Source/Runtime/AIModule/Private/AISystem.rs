use crate::ai_config::FAIConfig;

/// World AI system coordinator owning global AI settings, random seed, and subsystem handles matching UE 6 UAISystem.
#[derive(Debug, Clone)]
pub struct UAISystem {
    pub config: FAIConfig,
    pub random_seed: u64,
    pub hot_spot_manager_class: String,
    pub perception_system_class: String,
    pub env_query_manager_class: String,
    pub play_started: bool,
    pub registered_controllers: Vec<u64>,
}

impl Default for UAISystem {
    /// Construct a UAISystem with UE 6 default acceptance radius `5.0` and subsystem names.
    fn default() -> Self {
        Self {
            config: FAIConfig::default(),
            random_seed: 0,
            hot_spot_manager_class: "AIHotSpotManager".to_string(),
            perception_system_class: "AIPerceptionSystem".to_string(),
            env_query_manager_class: "EnvQueryManager".to_string(),
            play_started: false,
            registered_controllers: Vec::new(),
        }
    }
}

impl UAISystem {
    /// Begin world play and initialize active AI subsystems.
    pub fn start_play(&mut self) {
        self.play_started = true;
    }

    /// Clean up world references on teardown matching UE 6 UAISystem::CleanupWorld.
    pub fn cleanup_world(&mut self, clear_session_info: bool) {
        self.play_started = false;
        if clear_session_info {
            self.registered_controllers.clear();
        }
    }

    /// Register an AI controller ID with the world AI system.
    pub fn register_controller(&mut self, controller_id: u64) {
        if !self.registered_controllers.contains(&controller_id) {
            self.registered_controllers.push(controller_id);
        }
    }

    /// Generate the next deterministic pseudo-random float in `[0, 1)` from the AI random stream.
    pub fn next_random_f32(&mut self) -> f32 {
        self.random_seed = self
            .random_seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.random_seed >> 40) as f32) / ((1u32 << 24) as f32)
    }
}
