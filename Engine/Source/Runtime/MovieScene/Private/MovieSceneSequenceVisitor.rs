use crate::movie_scene_sequence::UMovieSceneSequence;
use crate::movie_scene_track::UMovieSceneTrack;

/// Sequence hierarchy traversal visitor matching UE 6 UE::MovieScene::VisitSequence.
pub struct FMovieSceneSequenceVisitor;

impl FMovieSceneSequenceVisitor {
    /// Visit every top-level and object-bound track inside `sequence`.
    pub fn visit_tracks<F>(sequence: &UMovieSceneSequence, mut visitor: F)
    where
        F: FnMut(Option<u128>, &UMovieSceneTrack),
    {
        for track in &sequence.movie_scene.tracks {
            visitor(None, track);
        }
        for binding in &sequence.movie_scene.object_bindings {
            for track in &binding.tracks {
                visitor(Some(binding.object_guid), track);
            }
        }
    }
}
