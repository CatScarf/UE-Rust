use crate::ai_perception_types::dist_sq_3d;
use crate::env_query_generator::{IEnvQueryGenerator, UEnvQueryGenerator};
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// World actor class search generator matching UE 6 UEnvQueryGenerator_ActorsOfClass.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_ActorsOfClass {
    pub base: UEnvQueryGenerator,
    pub searched_actor_class: String,
    pub generate_only_actors_in_radius: bool,
    pub search_radius: f32,
}

impl Default for UEnvQueryGenerator_ActorsOfClass {
    /// Initialize actor-of-class generator with 500 cm default radius.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator::new("ActorsOfClass"),
            searched_actor_class: String::new(),
            generate_only_actors_in_radius: true,
            search_radius: 500.0,
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_ActorsOfClass {
    /// Emit actors present in `context` within `search_radius` of the first context origin.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        let origin = context.locations.first().copied();
        let radius_sq = self.search_radius * self.search_radius;
        for (idx, &actor_id) in context.actor_ids.iter().enumerate() {
            let loc = context.locations.get(idx).copied().unwrap_or([0.0; 3]);
            if self.generate_only_actors_in_radius
                && let Some(center) = origin
                && dist_sq_3d(center, loc) > radius_sq
            {
                continue;
            }
            let rot = context.rotations.get(idx).copied().unwrap_or([0.0; 3]);
            out_items.push(FEnvQueryItem::from_actor(actor_id, loc, rot));
        }
    }
}
