/// Hierarchical track/binding organization folder matching UE 6 UMovieSceneFolder.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneFolder {
    pub folder_name: String,
    pub child_folders: Vec<UMovieSceneFolder>,
    pub child_track_names: Vec<String>,
    pub child_object_binding_guids: Vec<u128>,
    pub sorting_order: i32,
}

impl UMovieSceneFolder {
    /// Create an empty folder with `folder_name`.
    pub fn new(folder_name: impl Into<String>) -> Self {
        Self {
            folder_name: folder_name.into(),
            ..Self::default()
        }
    }
}
