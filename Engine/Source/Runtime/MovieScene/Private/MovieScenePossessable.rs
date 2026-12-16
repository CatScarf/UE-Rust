/// External scene actor/component binding descriptor matching UE 6 FMovieScenePossessable.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieScenePossessable {
    pub guid: u128,
    pub name: String,
    pub parent_guid: u128,
    pub tags: Vec<String>,
    pub spawnable_object_binding_id: u128,
}

impl FMovieScenePossessable {
    /// Construct a possessable binding descriptor with GUID and display name.
    pub fn new(guid: u128, name: impl Into<String>) -> Self {
        Self {
            guid,
            name: name.into(),
            ..Self::default()
        }
    }
}
