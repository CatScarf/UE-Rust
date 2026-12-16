use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_time_helpers::FMovieSceneFrameRange;

/// Single range node in an evaluation tree matching UE 6 FMovieSceneEvaluationTreeNode.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvaluationTreeNode<T> {
    pub range: FMovieSceneFrameRange,
    pub payloads: Vec<T>,
}

/// Interval tree indexing active evaluation payloads across frames matching UE 6 TMovieSceneEvaluationTree.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvaluationTree<T> {
    pub nodes: Vec<FMovieSceneEvaluationTreeNode<T>>,
}

impl<T: Clone> FMovieSceneEvaluationTree<T> {
    /// Insert `payload` covering `range`.
    pub fn add(&mut self, range: FMovieSceneFrameRange, payload: T) {
        if let Some(existing) = self.nodes.iter_mut().find(|n| n.range == range) {
            existing.payloads.push(payload);
        } else {
            self.nodes.push(FMovieSceneEvaluationTreeNode {
                range,
                payloads: vec![payload],
            });
        }
    }

    /// Query all payloads whose range contains `frame`.
    pub fn iterate_at(&self, frame: FFrameNumber) -> Vec<&T> {
        self.nodes
            .iter()
            .filter(|n| n.range.contains(frame))
            .flat_map(|n| n.payloads.iter())
            .collect()
    }
}
