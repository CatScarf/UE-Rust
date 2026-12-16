use std::collections::BTreeMap;
use ue_core::transform::FVector;

/// Avoidance sampling quality profile matching UE 6 FCrowdAvoidanceConfig.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FCrowdAvoidanceConfig {
    pub velocity_bias: f32,
    pub desired_velocity_weight: f32,
    pub current_velocity_weight: f32,
    pub side_bias_weight: f32,
    pub impact_time_weight: f32,
    pub impact_time_range: f32,
    pub adaptive_divisions: u8,
    pub adaptive_rings: u8,
    pub adaptive_depth: u8,
}

impl Default for FCrowdAvoidanceConfig {
    /// Construct UE 6 medium-quality RVO avoidance sampling config.
    fn default() -> Self {
        Self {
            velocity_bias: 0.4,
            desired_velocity_weight: 2.0,
            current_velocity_weight: 0.75,
            side_bias_weight: 0.75,
            impact_time_weight: 2.5,
            impact_time_range: 2.5,
            adaptive_divisions: 7,
            adaptive_rings: 2,
            adaptive_depth: 5,
        }
    }
}

/// Per-agent crowd simulation state matching UE 6 FCrowdAgentData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FCrowdAgentData {
    pub agent_id: u64,
    pub position: FVector,
    pub velocity: FVector,
    pub desired_velocity: FVector,
    pub radius: f32,
    pub max_speed: f32,
    pub separation_weight: f32,
    pub avoidance_group: i32,
    pub groups_to_avoid: i32,
    pub is_valid: bool,
}

/// Detour-style multi-agent crowd avoidance manager matching UE 6 UCrowdManager.
#[derive(Debug, Clone)]
pub struct UCrowdManager {
    pub max_agents: usize,
    pub max_agent_radius: f32,
    pub separation_dir_clamp: f32,
    pub path_optimization_range: f32,
    pub avoidance_config: Vec<FCrowdAvoidanceConfig>,
    pub agents: BTreeMap<u64, FCrowdAgentData>,
}

impl Default for UCrowdManager {
    /// Construct a crowd manager with UE 6 default `max_agents = 50` and `max_agent_radius = 300.0`.
    fn default() -> Self {
        Self {
            max_agents: 50,
            max_agent_radius: 300.0,
            separation_dir_clamp: 0.0,
            path_optimization_range: 1000.0,
            avoidance_config: vec![FCrowdAvoidanceConfig::default()],
            agents: BTreeMap::new(),
        }
    }
}

impl UCrowdManager {
    /// Register an agent into the crowd simulation when below `max_agents`.
    pub fn register_agent(&mut self, mut data: FCrowdAgentData) -> bool {
        if !self.agents.contains_key(&data.agent_id) && self.agents.len() >= self.max_agents {
            return false;
        }
        data.is_valid = true;
        self.agents.insert(data.agent_id, data);
        true
    }

    /// Unregister an agent from the crowd simulation.
    pub fn unregister_agent(&mut self, agent_id: u64) -> bool {
        self.agents.remove(&agent_id).is_some()
    }

    /// Step crowd separation and velocity steering by `delta_time` seconds.
    pub fn tick(&mut self, delta_time: f32) {
        if delta_time <= 0.0 || self.agents.is_empty() {
            return;
        }
        let snapshot: Vec<FCrowdAgentData> = self.agents.values().cloned().collect();
        let dt = f64::from(delta_time);
        for agent in self.agents.values_mut() {
            let mut steer = agent.desired_velocity;
            for other in &snapshot {
                if other.agent_id == agent.agent_id
                    || (agent.groups_to_avoid & other.avoidance_group) == 0
                {
                    continue;
                }
                let dx = agent.position[0] - other.position[0];
                let dy = agent.position[1] - other.position[1];
                let dist_sq = dx * dx + dy * dy;
                let min_sep = f64::from(agent.radius + other.radius);
                if dist_sq > 1.0e-8 && dist_sq < min_sep * min_sep * 4.0 {
                    let dist = dist_sq.sqrt();
                    let push = f64::from(agent.separation_weight.max(1.0))
                        * ((min_sep * 2.0 - dist) / (min_sep * 2.0))
                        * f64::from(agent.max_speed);
                    steer[0] += (dx / dist) * push;
                    steer[1] += (dy / dist) * push;
                }
            }
            let speed = (steer[0] * steer[0] + steer[1] * steer[1]).sqrt();
            let max_s = f64::from(agent.max_speed.max(0.0));
            if speed > max_s && speed > 1.0e-8 {
                let s = max_s / speed;
                steer[0] *= s;
                steer[1] *= s;
            }
            agent.velocity = steer;
            agent.position[0] += steer[0] * dt;
            agent.position[1] += steer[1] * dt;
        }
    }
}
