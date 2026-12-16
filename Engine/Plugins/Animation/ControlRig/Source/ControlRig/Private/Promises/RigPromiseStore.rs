use crate::rig_promise::{FRigPromise, FRigPromiseKey};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// Console variable name gating the ControlRig promise system.
pub const ENABLE_PROMISES_CVAR_NAME: &str = "ControlRig.Promises.Enable";

static PROMISES_ENABLED: AtomicBool = AtomicBool::new(false);

/// Return whether the ControlRig promise system is globally enabled.
pub fn are_promises_enabled() -> bool {
    PROMISES_ENABLED.load(Ordering::Relaxed)
}

/// Set whether the ControlRig promise system is globally enabled.
pub fn set_promises_enabled(enabled: bool) {
    PROMISES_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Bitmask flags on a promise store matching UE 6 ERigPromiseStoreFlags.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ERigPromiseStoreFlags(pub u8);

impl ERigPromiseStoreFlags {
    pub const NONE: Self = Self(0);
    pub const INITIALIZED: Self = Self(1 << 0);
    pub const STABLE_IDS: Self = Self(1 << 1);

    /// Return true when all bits in `flag` are set.
    pub const fn has(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Add `flag` bits into this mask.
    pub fn add(&mut self, flag: Self) {
        self.0 |= flag.0;
    }
}

/// Store holding tenable and untenable rig promises matching UE 6 FRigPromiseStore.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigPromiseStore {
    flags: ERigPromiseStoreFlags,
    short_labels: BTreeMap<FRigPromiseKey, String>,
    tenable_promises: Vec<FRigPromise>,
    untenable_promises: Vec<FRigPromise>,
}

impl FRigPromiseStore {
    /// Order-independent multiset equality matching UE 6 FRigPromiseStore::ArePromisesEqual.
    pub fn are_promises_equal(&self, other: &Self) -> bool {
        fn arrays_identical(a: &[FRigPromise], b: &[FRigPromise]) -> bool {
            if a.len() != b.len() {
                return false;
            }
            let mut unmatched: Vec<&FRigPromise> = b.iter().collect();
            for item in a {
                let Some(pos) = unmatched.iter().position(|candidate| *candidate == item) else {
                    return false;
                };
                unmatched.swap_remove(pos);
            }
            true
        }
        arrays_identical(&self.tenable_promises, &other.tenable_promises)
            && arrays_identical(&self.untenable_promises, &other.untenable_promises)
    }

    /// Replace tenable and untenable promise lists and mark the store initialized.
    pub fn set_promises(
        &mut self,
        tenable_promises: Vec<FRigPromise>,
        untenable_promises: Vec<FRigPromise>,
    ) {
        self.tenable_promises = tenable_promises;
        self.untenable_promises = untenable_promises;
        self.flags.add(ERigPromiseStoreFlags::INITIALIZED);
    }

    /// Return promises guaranteed to be constructed.
    pub fn tenable_promises(&self) -> &[FRigPromise] {
        &self.tenable_promises
    }

    /// Return promises not guaranteed to be constructed.
    pub fn untenable_promises(&self) -> &[FRigPromise] {
        &self.untenable_promises
    }

    /// Return the store flags.
    pub fn flags(&self) -> ERigPromiseStoreFlags {
        self.flags
    }

    /// Return remembered short labels keyed by promise key.
    pub fn short_labels(&self) -> &BTreeMap<FRigPromiseKey, String> {
        &self.short_labels
    }

    /// Replace remembered short labels map.
    pub fn set_short_labels(&mut self, labels: BTreeMap<FRigPromiseKey, String>) {
        self.short_labels = labels;
    }

    /// Record that spawned promise IDs in this store are deterministic stable IDs.
    pub fn mark_stable_ids(&mut self) {
        self.flags.add(ERigPromiseStoreFlags::STABLE_IDS);
    }
}
