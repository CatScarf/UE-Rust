/// Sequencer object binding handle combining GUID and sequence ID matching UE 6 FMovieSceneObjectBindingID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FMovieSceneObjectBindingID {
    pub guid: u128,
    pub sequence_id: u32,
    pub resolve_parent_index: i32,
}

impl FMovieSceneObjectBindingID {
    /// Construct a local binding ID referencing `guid` inside `sequence_id`.
    pub fn new(guid: u128, sequence_id: u32) -> Self {
        Self {
            guid,
            sequence_id,
            resolve_parent_index: 0,
        }
    }

    /// Return true when `guid` is non-zero.
    pub fn is_valid(&self) -> bool {
        self.guid != 0
    }
}
