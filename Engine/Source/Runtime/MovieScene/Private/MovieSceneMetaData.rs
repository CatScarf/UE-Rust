/// Authorship and notes metadata attached to a sequence matching UE 6 UMovieSceneMetaData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneMetaData {
    pub author: String,
    pub created_unix_secs: i64,
    pub notes: String,
}

impl UMovieSceneMetaData {
    /// Construct metadata with author name and notes.
    pub fn new(author: impl Into<String>, notes: impl Into<String>) -> Self {
        Self {
            author: author.into(),
            created_unix_secs: 0,
            notes: notes.into(),
        }
    }
}
