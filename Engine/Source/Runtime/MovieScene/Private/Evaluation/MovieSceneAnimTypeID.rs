/// Unique animation token type identifier matching UE 6 FMovieSceneAnimTypeID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FMovieSceneAnimTypeID(pub u64);

impl FMovieSceneAnimTypeID {
    /// Derive a deterministic FNV-1a 64-bit anim type ID from a type name.
    pub fn from_name(name: &str) -> Self {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in name.bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Self(hash)
    }
}
