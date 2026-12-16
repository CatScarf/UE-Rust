/// Per-binding stateful track instance matching UE 6 UMovieSceneTrackInstance.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneTrackInstance {
    pub animated_object_id: u64,
    pub is_root_track_instance: bool,
    pub input_section_ids: Vec<usize>,
    pub update_count: u64,
}

impl UMovieSceneTrackInstance {
    /// Initialize track instance for `animated_object_id`.
    pub fn initialize(&mut self, animated_object_id: u64, is_root: bool) {
        self.animated_object_id = animated_object_id;
        self.is_root_track_instance = is_root;
    }

    /// Apply current frame input sections and increment update counter.
    pub fn animate(&mut self, section_ids: Vec<usize>) {
        self.input_section_ids = section_ids;
        self.update_count = self.update_count.saturating_add(1);
    }
}
