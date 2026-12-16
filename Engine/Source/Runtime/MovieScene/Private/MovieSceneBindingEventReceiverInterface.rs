/// Lifecycle receiver for dynamically bound Sequencer objects matching UE 6 IMovieSceneBindingEventReceiverInterface.
pub trait IMovieSceneBindingEventReceiverInterface {
    /// Invoked when an object is bound into `sequence_id`.
    fn on_object_bound_by_sequencer(&mut self, sequence_id: u32, binding_guid: u128);

    /// Invoked when an object is unbound from `sequence_id`.
    fn on_object_unbound_by_sequencer(&mut self, sequence_id: u32, binding_guid: u128);
}
