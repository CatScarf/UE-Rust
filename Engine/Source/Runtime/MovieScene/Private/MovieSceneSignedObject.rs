/// Signature-tracked Sequencer object base matching UE 6 UMovieSceneSignedObject.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneSignedObject {
    pub signature: u128,
}

impl UMovieSceneSignedObject {
    /// Bump object signature to invalidate cached evaluation templates.
    pub fn mark_as_changed(&mut self) {
        self.signature = self
            .signature
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            ^ 0x9E37_79B9_7F4A_7C15;
    }

    /// Return current signature digest.
    pub fn get_signature(&self) -> u128 {
        self.signature
    }
}
