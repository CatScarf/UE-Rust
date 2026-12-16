/// Custom object binding extension point matching UE 6 UMovieSceneCustomBinding.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneCustomBinding {
    pub binding_type_name: String,
    pub base_engine_priority: i32,
    pub base_custom_priority: i32,
}

impl UMovieSceneCustomBinding {
    /// Return true when this custom binding can resolve objects at runtime.
    pub fn supports_binding_creation_from_object(&self) -> bool {
        !self.binding_type_name.is_empty()
    }
}
