use std::collections::BTreeSet;

/// Per-particle collision constraint behavior flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ECollisionConstraintFlags {
    None = 0,
    BroadPhaseIgnoreCollisions = 1,
    SmoothEdgeCollisions = 2,
    DummyFlag = 3,
}

impl ECollisionConstraintFlags {
    /// Return the numeric bit value of the flag.
    pub fn bits(self) -> u32 {
        self as u32
    }
}

/// Manager tracking particle pairs that ignore collisions with each other.
#[derive(Clone, Debug, Default)]
pub struct FIgnoreCollisionManager {
    ignored_pairs: BTreeSet<(u64, u64)>,
    external_timestamp: i32,
}

impl FIgnoreCollisionManager {
    /// Construct an empty ignore collision manager.
    pub fn new() -> Self {
        Self {
            ignored_pairs: BTreeSet::new(),
            external_timestamp: -1,
        }
    }

    /// Canonicalize a particle pair for set storage.
    fn pair_key(body0: u64, body1: u64) -> (u64, u64) {
        if body0 <= body1 {
            (body0, body1)
        } else {
            (body1, body0)
        }
    }

    /// Add an ignored collision pair.
    pub fn add_ignore_collisions_for(&mut self, body0: u64, body1: u64) {
        self.ignored_pairs.insert(Self::pair_key(body0, body1));
    }

    /// Remove an ignored collision pair and return whether it existed.
    pub fn remove_ignore_collisions_for(&mut self, body0: u64, body1: u64) -> usize {
        usize::from(self.ignored_pairs.remove(&Self::pair_key(body0, body1)))
    }

    /// Report whether a pair is currently ignored.
    pub fn is_ignored(&self, body0: u64, body1: u64) -> bool {
        self.ignored_pairs.contains(&Self::pair_key(body0, body1))
    }

    /// Return the number of ignored collision pairs.
    pub fn num_ignored_pairs(&self) -> usize {
        self.ignored_pairs.len()
    }

    /// Clear all ignored pairs.
    pub fn reset(&mut self) {
        self.ignored_pairs.clear();
        self.external_timestamp = -1;
    }

    /// Record an external producer storage timestamp.
    pub fn push_producer_storage_data_external(&mut self, timestamp: i32) {
        self.external_timestamp = timestamp;
    }

    /// Return the last recorded external timestamp.
    pub fn get_external_timestamp(&self) -> i32 {
        self.external_timestamp
    }
}
