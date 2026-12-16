use crate::ai_perception_component::UAIPerceptionComponent;
use crate::ai_perception_types::{FAISenseID, dist_sq_3d};
use crate::env_query_generator::UEnvQueryGenerator;
use crate::env_query_types::FEnvQueryItem;
use ue_core::transform::FVector;

/// Perception-backed actor generator matching UE 6 UEnvQueryGenerator_PerceivedActors.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_PerceivedActors {
    pub base: UEnvQueryGenerator,
    pub search_radius: f32,
    pub sense_to_use: Option<FAISenseID>,
    pub include_known_actors: bool,
}

impl Default for UEnvQueryGenerator_PerceivedActors {
    /// Initialize perceived-actors generator with unrestricted radius.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator::new("PerceivedActors"),
            search_radius: -1.0,
            sense_to_use: None,
            include_known_actors: true,
        }
    }
}

impl UEnvQueryGenerator_PerceivedActors {
    /// Emit perceived targets from `perception` optionally filtered by `origin` and `search_radius`.
    pub fn generate_from_perception(
        &self,
        perception: &UAIPerceptionComponent,
        origin: FVector,
        out_items: &mut Vec<FEnvQueryItem>,
    ) {
        let radius_sq = self.search_radius * self.search_radius;
        for target in perception.get_currently_perceived_targets(self.sense_to_use) {
            if self.search_radius > 0.0 && dist_sq_3d(origin, target.location) > radius_sq {
                continue;
            }
            out_items.push(FEnvQueryItem::from_actor(
                target.actor_id,
                target.location,
                [0.0; 3],
            ));
        }
    }
}
