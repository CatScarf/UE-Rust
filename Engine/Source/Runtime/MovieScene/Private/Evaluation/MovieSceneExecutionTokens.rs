/// Deferred execution token payload matching UE 6 IMovieSceneExecutionToken.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneExecutionToken {
    pub scope_object_id: u64,
    pub property_name: String,
    pub scalar_value: f64,
    pub order: i32,
}

/// Ordered queue of deferred execution tokens matching UE 6 FMovieSceneExecutionTokens.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneExecutionTokens {
    pub ordered_tokens: Vec<FMovieSceneExecutionToken>,
}

impl FMovieSceneExecutionTokens {
    /// Enqueue a deferred execution token.
    pub fn add(&mut self, token: FMovieSceneExecutionToken) {
        self.ordered_tokens.push(token);
    }

    /// Sort tokens by execution `order` and drain them for application.
    pub fn drain_sorted(&mut self) -> Vec<FMovieSceneExecutionToken> {
        self.ordered_tokens.sort_by_key(|t| t.order);
        std::mem::take(&mut self.ordered_tokens)
    }
}
