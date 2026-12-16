use ue_core::transform::FVector;

/// Sight visibility query context matching UE 6 FAISightTarget::FTargetContext.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FAISightVisibilityContext {
    pub observer_location: FVector,
    pub observer_actor_id: u64,
    pub last_seen_location: FVector,
}

/// Custom line-of-sight target interface matching UE 6 IAISightTargetInterface.
pub trait IAISightTargetInterface {
    /// Evaluate whether `observer_location` can see this target and output seen location and strength.
    fn can_be_seen_from(&self, context: &FAISightVisibilityContext) -> Option<(FVector, f32)>;
}
