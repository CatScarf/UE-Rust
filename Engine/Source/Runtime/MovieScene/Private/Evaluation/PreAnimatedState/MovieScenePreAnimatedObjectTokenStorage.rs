use std::collections::HashMap;

/// Legacy object-scoped restore token store matching UE 6 FAnimTypePreAnimatedStateObjectStorage.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieScenePreAnimatedObjectTokenStorage {
    pub tokens: HashMap<(u64, u64), Vec<u8>>,
}

impl FMovieScenePreAnimatedObjectTokenStorage {
    /// Save opaque restore token bytes for `(object_id, anim_type_id)`.
    pub fn save_token(&mut self, object_id: u64, anim_type_id: u64, payload: Vec<u8>) {
        self.tokens
            .entry((object_id, anim_type_id))
            .or_insert(payload);
    }

    /// Drain all restore tokens associated with `object_id`.
    pub fn restore_object(&mut self, object_id: u64) -> usize {
        let before = self.tokens.len();
        self.tokens.retain(|&(obj, _), _| obj != object_id);
        before - self.tokens.len()
    }
}
