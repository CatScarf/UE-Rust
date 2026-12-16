/// Editorial shot metadata matching UE 6 UMovieSceneShotMetaData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneShotMetaData {
    pub is_no_good: Option<bool>,
    pub is_flagged: Option<bool>,
    pub is_recorded: Option<bool>,
    pub is_sub_sequence: Option<bool>,
    pub favorite_rating: Option<i32>,
}
