use crate::env_query_generator::{IEnvQueryGenerator, UEnvQueryGenerator};
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};
use ue_core::transform::FVector;

/// Blueprint-extensible item generator matching UE 6 UEnvQueryGenerator_BlueprintBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_BlueprintBase {
    pub base: UEnvQueryGenerator,
    pub generators_action_description: String,
    pub generated_locations: Vec<FVector>,
    pub generated_actors: Vec<(u64, FVector)>,
}

impl Default for UEnvQueryGenerator_BlueprintBase {
    /// Initialize blueprint generator base.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator::new("BlueprintGenerator"),
            generators_action_description: String::new(),
            generated_locations: Vec::new(),
            generated_actors: Vec::new(),
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_BlueprintBase {
    /// Emit queued blueprint-generated locations and actors.
    fn generate_items(&self, _context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        for &loc in &self.generated_locations {
            out_items.push(FEnvQueryItem::from_location(loc));
        }
        for &(actor_id, loc) in &self.generated_actors {
            out_items.push(FEnvQueryItem::from_actor(actor_id, loc, [0.0; 3]));
        }
    }
}
