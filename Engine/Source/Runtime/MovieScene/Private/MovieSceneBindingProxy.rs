/// Blueprint handle pairing a binding GUID with its owning sequence matching UE 6 FMovieSceneBindingProxy.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FMovieSceneBindingProxy {
    pub binding_id: u128,
    pub sequence_name: String,
}

impl FMovieSceneBindingProxy {
    /// Return true when both binding GUID and owning sequence name are populated.
    pub fn is_valid(&self) -> bool {
        self.binding_id != 0 && !self.sequence_name.is_empty()
    }
}
