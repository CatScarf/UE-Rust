use std::collections::HashMap;

/// Sequence signature change tracker for volatile sequences matching UE 6 FCompiledDataVolatilityManager.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneCompiledVolatilityManager {
    pub cached_signatures: HashMap<u32, u128>,
}

impl FMovieSceneCompiledVolatilityManager {
    /// Update cached signature for `sequence_id` and return true when recompilation is required.
    pub fn check_and_update(&mut self, sequence_id: u32, current_signature: u128) -> bool {
        match self
            .cached_signatures
            .insert(sequence_id, current_signature)
        {
            Some(prev) => prev != current_signature,
            None => true,
        }
    }
}
