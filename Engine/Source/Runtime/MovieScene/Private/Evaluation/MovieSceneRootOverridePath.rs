/// Stack of sub-sequence IDs from root to active sub-sequence matching UE 6 FMovieSceneRootOverridePath.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneRootOverridePath {
    pub root_path: Vec<u32>,
}

impl FMovieSceneRootOverridePath {
    /// Push a sub-sequence ID onto the path stack.
    pub fn push(&mut self, sequence_id: u32) {
        self.root_path.push(sequence_id);
    }

    /// Pop the innermost sub-sequence ID.
    pub fn pop(&mut self) -> Option<u32> {
        self.root_path.pop()
    }

    /// Compute deterministic combined ID matching UE 6 remap chain.
    pub fn remap(&self, local_id: u32) -> u32 {
        self.root_path
            .iter()
            .fold(local_id, |acc, &id| acc.wrapping_mul(16777619) ^ id)
    }
}
