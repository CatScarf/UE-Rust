use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_compiled_data_manager::FMovieSceneCompiledSequenceData;

/// Sequence updater scanning compiled track segments matching UE 6 ISequenceUpdater.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FFlatSequenceUpdater {
    pub last_evaluated_frame: Option<FFrameNumber>,
    pub active_sections: Vec<(usize, usize)>,
}

impl FFlatSequenceUpdater {
    /// Collect active `(track_index, section_index)` pairs at `frame` from `compiled`.
    pub fn populate_update_flags(
        &mut self,
        compiled: &FMovieSceneCompiledSequenceData,
        frame: FFrameNumber,
    ) -> &[(usize, usize)] {
        self.last_evaluated_frame = Some(frame);
        self.active_sections.clear();
        for (track_idx, segments) in compiled.track_segments.iter().enumerate() {
            for seg in segments {
                if seg.range.contains(frame) {
                    for &sec_idx in &seg.section_indices {
                        self.active_sections.push((track_idx, sec_idx));
                    }
                }
            }
        }
        &self.active_sections
    }
}
