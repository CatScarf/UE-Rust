use crate::movie_scene_property_binding::FMovieScenePropertyBinding;
use std::collections::HashMap;

/// Runtime cached property accessor table matching UE 6 FTrackInstancePropertyBindings.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FTrackInstancePropertyBindings {
    pub binding: FMovieScenePropertyBinding,
    pub setter_function_name: String,
    pub cached_property_offsets: HashMap<u64, usize>,
}

impl FTrackInstancePropertyBindings {
    /// Construct property bindings for a named property path and optional custom setter.
    pub fn new(
        property_name: impl Into<String>,
        property_path: impl Into<String>,
        setter_function_name: impl Into<String>,
    ) -> Self {
        Self {
            binding: FMovieScenePropertyBinding::new(property_name, property_path),
            setter_function_name: setter_function_name.into(),
            cached_property_offsets: HashMap::new(),
        }
    }

    /// Cache resolved property byte offset for `class_id`.
    pub fn cache_offset(&mut self, class_id: u64, offset: usize) {
        self.cached_property_offsets.insert(class_id, offset);
    }

    /// Look up cached property byte offset for `class_id`.
    pub fn get_offset(&self, class_id: u64) -> Option<usize> {
        self.cached_property_offsets.get(&class_id).copied()
    }
}
