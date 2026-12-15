/// Collision key for one pair of particles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FCollisionParticlePairKey {
    key: u64,
}

impl FCollisionParticlePairKey {
    /// Construct a particle pair key from two global particle identifiers.
    pub fn new(id0: u32, id1: u32, symmetric: bool) -> Self {
        Self::new_with_local_ids(id0, false, id1, false, symmetric)
    }

    /// Construct a particle pair key with local-id flags.
    pub fn new_with_local_ids(
        id0: u32,
        is_local0: bool,
        id1: u32,
        is_local1: bool,
        symmetric: bool,
    ) -> Self {
        let packed0 = (id0 & 0x7FFF_FFFF) | if is_local0 { 0x8000_0000 } else { 0 };
        let packed1 = (id1 & 0x7FFF_FFFF) | if is_local1 { 0x8000_0000 } else { 0 };
        let (first, second) = if !symmetric || (id0 & 0x7FFF_FFFF) < (id1 & 0x7FFF_FFFF) {
            (packed0, packed1)
        } else {
            (packed1, packed0)
        };
        Self {
            key: ((first as u64) << 32) | second as u64,
        }
    }

    /// Return the packed 64-bit key value.
    pub fn get_key(&self) -> u64 {
        self.key
    }

    /// Return a 32-bit hash combining the two key halves.
    pub fn get_hash(&self) -> u32 {
        let low = self.key as u32;
        let high = (self.key >> 32) as u32;
        low ^ (high + 0x9E37_79B9 + (low << 6) + (low >> 2))
    }
}

/// Collision key for two shapes within one particle pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FCollisionShapePairKey {
    key: u64,
}

impl FCollisionShapePairKey {
    /// Construct a shape pair key from two shape identifiers.
    pub fn new(shape_id0: i32, shape_id1: i32) -> Self {
        Self {
            key: ((shape_id0 as u32 as u64) << 32) | shape_id1 as u32 as u64,
        }
    }

    /// Return the packed 64-bit shape pair key.
    pub fn get_key(&self) -> u64 {
        self.key
    }
}
