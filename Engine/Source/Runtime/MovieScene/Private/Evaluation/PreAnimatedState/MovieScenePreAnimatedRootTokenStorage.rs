use std::collections::HashMap;

/// Global/root-scoped restore token store matching UE 6 FAnimTypePreAnimatedStateRootStorage.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieScenePreAnimatedRootTokenStorage {
    pub root_tokens: HashMap<u64, Vec<u8>>,
}

impl FMovieScenePreAnimatedRootTokenStorage {
    /// Save global restore token payload for `anim_type_id`.
    pub fn save_root_token(&mut self, anim_type_id: u64, payload: Vec<u8>) {
        self.root_tokens.entry(anim_type_id).or_insert(payload);
    }

    /// Clear and return count of restored global tokens.
    pub fn restore_all(&mut self) -> usize {
        let n = self.root_tokens.len();
        self.root_tokens.clear();
        n
    }
}
