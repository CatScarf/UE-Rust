/// Target UObject property path binding matching UE 6 FMovieScenePropertyBinding.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FMovieScenePropertyBinding {
    pub property_name: String,
    pub property_path: String,
    pub can_use_class_lookup: bool,
}

impl FMovieScenePropertyBinding {
    /// Create a property binding from display name and dotted path.
    pub fn new(property_name: impl Into<String>, property_path: impl Into<String>) -> Self {
        Self {
            property_name: property_name.into(),
            property_path: property_path.into(),
            can_use_class_lookup: true,
        }
    }
}
