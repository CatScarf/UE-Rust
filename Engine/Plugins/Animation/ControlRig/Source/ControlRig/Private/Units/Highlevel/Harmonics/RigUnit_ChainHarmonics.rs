use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Reach configuration for FRigUnit_ChainHarmonics matching UE 6 FRigUnit_ChainHarmonics_Reach.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitChainHarmonicsReach {
    pub enabled: bool,
    pub reach_target: [f64; 3],
    pub reach_axis: [f64; 3],
    pub reach_minimum: f32,
    pub reach_maximum: f32,
}

impl Default for FRigUnitChainHarmonicsReach {
    /// Initialize disabled reach with `+X` axis and `[0, 1]` range.
    fn default() -> Self {
        Self {
            enabled: false,
            reach_target: [0.0; 3],
            reach_axis: [1.0, 0.0, 0.0],
            reach_minimum: 0.0,
            reach_maximum: 1.0,
        }
    }
}

/// Wave parameters for FRigUnit_ChainHarmonics matching UE 6 FRigUnit_ChainHarmonics_Wave.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitChainHarmonicsWave {
    pub enabled: bool,
    pub wave_frequency: [f64; 3],
    pub wave_amplitude: [f64; 3],
    pub wave_offset: [f64; 3],
    pub wave_noise: [f64; 3],
    pub wave_minimum: f32,
    pub wave_maximum: f32,
}

impl Default for FRigUnitChainHarmonicsWave {
    /// Initialize enabled wave with unit frequency and `[0, 1]` envelope.
    fn default() -> Self {
        Self {
            enabled: true,
            wave_frequency: [1.0; 3],
            wave_amplitude: [5.0, 0.0, 0.0],
            wave_offset: [0.0; 3],
            wave_noise: [0.0; 3],
            wave_minimum: 0.0,
            wave_maximum: 1.0,
        }
    }
}

/// Pendulum/drag parameters for FRigUnit_ChainHarmonics matching UE 6 FRigUnit_ChainHarmonics_Pendulum.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitChainHarmonicsPendulum {
    pub enabled: bool,
    pub pendulum_stiffness: f32,
    pub pendulum_gravity: [f64; 3],
    pub pendulum_blend: f32,
    pub pendulum_drag: f32,
    pub pendulum_minimum: f32,
    pub pendulum_maximum: f32,
    pub max_velocity: f32,
}

impl Default for FRigUnitChainHarmonicsPendulum {
    /// Initialize with UE 6 default gravity `(0, 0, -980)` and drag `0.05`.
    fn default() -> Self {
        Self {
            enabled: true,
            pendulum_stiffness: 0.5,
            pendulum_gravity: [0.0, 0.0, -980.0],
            pendulum_blend: 0.5,
            pendulum_drag: 0.05,
            pendulum_minimum: 0.0,
            pendulum_maximum: 1.0,
            max_velocity: 100.0,
        }
    }
}

/// Procedural wave and pendulum simulation along a bone chain matching UE 6 FRigUnit_ChainHarmonics.
#[derive(Debug, Clone)]
pub struct FRigUnitChainHarmonics {
    pub chain_root: String,
    pub speed: [f64; 3],
    pub reach: FRigUnitChainHarmonicsReach,
    pub wave: FRigUnitChainHarmonicsWave,
    pub pendulum: FRigUnitChainHarmonicsPendulum,
    pub time: [f64; 3],
    pub items: Vec<FRigElementKey>,
}

impl Default for FRigUnitChainHarmonics {
    /// Initialize with unit speed and default reach/wave/pendulum parameters.
    fn default() -> Self {
        Self {
            chain_root: String::new(),
            speed: [1.0; 3],
            reach: FRigUnitChainHarmonicsReach::default(),
            wave: FRigUnitChainHarmonicsWave::default(),
            pendulum: FRigUnitChainHarmonicsPendulum::default(),
            time: [0.0; 3],
            items: Vec::new(),
        }
    }
}

impl FRigUnit for FRigUnitChainHarmonics {
    /// Advance chain wave phase and apply progressive wave displacement along the chain.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let dt = f64::from(context.delta_time);
        for c in 0..3 {
            self.time[c] += self.speed[c] * dt;
        }
        if !self.wave.enabled {
            return;
        }
        let root_key = FRigElementKey::new(self.chain_root.clone(), ERigElementType::Bone);
        if self.items.is_empty() && context.hierarchy.index_of(&root_key).is_some() {
            self.items.push(root_key);
        }
        let n = self.items.len().max(1);
        for (i, key) in self.items.iter().enumerate() {
            let Some(idx) = context.hierarchy.index_of(key) else {
                continue;
            };
            let ratio = i as f64 / n as f64;
            let mut xf = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentGlobal);
            for c in 0..3 {
                let phase =
                    self.time[c] + self.wave.wave_offset[c] + self.wave.wave_frequency[c] * ratio;
                xf.translation[c] += phase.sin() * self.wave.wave_amplitude[c] * ratio;
            }
            context
                .hierarchy
                .set_transform(idx, xf, ERigTransformType::CurrentGlobal, false);
        }
    }
}
