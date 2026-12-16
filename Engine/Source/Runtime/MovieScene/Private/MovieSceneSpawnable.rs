/// Spawn ownership policy matching UE 6 ESpawnOwnership.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ESpawnOwnership {
    #[default]
    InnerSequence = 0,
    RootSequence = 1,
    External = 2,
}

/// Sequence-owned spawnable template descriptor matching UE 6 FMovieSceneSpawnable.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneSpawnable {
    pub guid: u128,
    pub name: String,
    pub template_class_name: String,
    pub ownership: ESpawnOwnership,
    pub child_possessables: Vec<u128>,
    pub tags: Vec<String>,
    pub continuously_respawn: bool,
    pub net_addressable_name: bool,
    pub evaluate_tracks_when_not_spawned: bool,
}

impl FMovieSceneSpawnable {
    /// Construct a spawnable descriptor with GUID, name, and template class.
    pub fn new(
        guid: u128,
        name: impl Into<String>,
        template_class_name: impl Into<String>,
    ) -> Self {
        Self {
            guid,
            name: name.into(),
            template_class_name: template_class_name.into(),
            ..Self::default()
        }
    }
}
