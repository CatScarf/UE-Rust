/// Per-instance sub-sequence override data container matching UE 6 FMovieSceneSequenceInstanceData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneSequenceInstanceData {
    pub operand_offset: i32,
    pub time_scale: f64,
    pub metadata_tag: String,
}
