/// Runtime marker tagging actors spawned by Sequencer matching UE 6 FMovieSceneSpawnableAnnotation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FMovieSceneSpawnableAnnotation {
    pub object_binding_id: u128,
    pub sequence_id: u32,
    pub actor_id: u64,
}

impl FMovieSceneSpawnableAnnotation {
    /// Create a spawnable annotation for `actor_id`.
    pub fn new(actor_id: u64, object_binding_id: u128, sequence_id: u32) -> Self {
        Self {
            object_binding_id,
            sequence_id,
            actor_id,
        }
    }
}
