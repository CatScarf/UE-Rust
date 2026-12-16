use crate::env_query_generator::{IEnvQueryGenerator, UEnvQueryGenerator};
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// Single-point generator emitting context locations matching UE 6 UEnvQueryGenerator_CurrentLocation.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UEnvQueryGenerator_CurrentLocation {
    pub base: UEnvQueryGenerator,
}

impl Default for UEnvQueryGenerator_CurrentLocation {
    /// Initialize current-location generator.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator::new("CurrentLocation"),
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_CurrentLocation {
    /// Emit each context location as an EQS point item.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        for &loc in &context.locations {
            out_items.push(FEnvQueryItem::from_location(loc));
        }
    }
}
