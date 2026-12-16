use crate::ai_perception_types::{FAIStimulus, FPerceptionTarget};

/// Observer callback interface matching UE 6 IAIPerceptionObserverInterface.
pub trait IAIPerceptionObserverInterface {
    /// Notify observer that perception updated for `target` with `stimulus`.
    fn on_target_perception_updated(&mut self, target: &FPerceptionTarget, stimulus: &FAIStimulus);

    /// Notify observer that `target` was forgotten.
    fn on_target_perception_forgotten(&mut self, _target: &FPerceptionTarget) {}
}
