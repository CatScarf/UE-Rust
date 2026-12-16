use crate::ai_perception_types::FAISenseID;
use crate::ai_sense::UAISenseConfig;

/// Damage sense configuration matching UE 6 UAISenseConfig_Damage.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISenseConfig_Damage {
    pub base: UAISenseConfig,
}

impl Default for UAISenseConfig_Damage {
    /// Initialize damage sense config with red debug color.
    fn default() -> Self {
        Self {
            base: UAISenseConfig {
                sense_id: FAISenseID::DAMAGE,
                max_age: 0.0,
                starts_enabled: true,
                debug_color: [255, 0, 0, 255],
            },
        }
    }
}
