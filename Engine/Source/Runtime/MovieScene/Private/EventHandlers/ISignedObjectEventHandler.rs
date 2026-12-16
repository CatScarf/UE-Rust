/// Signature change callback interface matching UE 6 UE::MovieScene::ISignedObjectEventHandler.
pub trait ISignedObjectEventHandler {
    /// Invoked after an object's signature changes to `new_signature`.
    fn on_modified_indirectly(&mut self, new_signature: u128);
}
