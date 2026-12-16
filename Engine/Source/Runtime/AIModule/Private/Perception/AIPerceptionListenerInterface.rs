use crate::ai_perception_types::FPerceptionListenerID;

/// Listener owner interface matching UE 6 IAIPerceptionListenerInterface.
pub trait IAIPerceptionListenerInterface {
    /// Return the perception listener ID owned by this actor or controller.
    fn get_perception_listener_id(&self) -> FPerceptionListenerID;
}
