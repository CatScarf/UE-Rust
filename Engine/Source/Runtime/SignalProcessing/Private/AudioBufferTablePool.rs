use crate::audio_buffer_lifetime::FAudioBufferTable;
use std::sync::{Arc, Mutex, OnceLock};

/// Shared free list of retired `FAudioBufferTable` leases.
fn table_pool_free_list() -> &'static Mutex<Vec<Arc<Mutex<FAudioBufferTable>>>> {
    static FREE_TABLES: OnceLock<Mutex<Vec<Arc<Mutex<FAudioBufferTable>>>>> = OnceLock::new();
    FREE_TABLES.get_or_init(|| Mutex::new(Vec::new()))
}

/// RAII lease handle vending an `FAudioBufferTable` from the shared table pool.
#[derive(Default)]
pub struct FAudioBufferTableRef {
    table: Option<Arc<Mutex<FAudioBufferTable>>>,
    lease_id: u64,
}

impl FAudioBufferTableRef {
    /// Acquire a pooled `FAudioBufferTable` configured for `in_num_rows` by `in_num_frames`.
    pub fn acquire(in_num_rows: i32, in_num_frames: i32, in_owner: &str) -> Self {
        let pooled = {
            let mut free = match table_pool_free_list().lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            free.pop()
        };
        let table = match pooled {
            Some(existing) => {
                {
                    let mut guard = match existing.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    guard.reinitialize(in_num_rows, in_num_frames, in_owner);
                }
                existing
            }
            None => {
                let mut created = FAudioBufferTable::new(in_num_rows, in_num_frames, in_owner);
                created.from_pool = true;
                Arc::new(Mutex::new(created))
            }
        };
        let lease_id = {
            let guard = match table.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.get_table_id()
        };
        Self {
            table: Some(table),
            lease_id,
        }
    }

    /// Return whether this lease currently holds an active table.
    pub fn is_valid(&self) -> bool {
        self.table.is_some()
    }

    /// Return the active table handle if still held.
    pub fn table(&self) -> Option<Arc<Mutex<FAudioBufferTable>>> {
        self.table.clone()
    }

    /// Run a read closure against the leased table when valid.
    pub fn with<R>(&self, f: impl FnOnce(&FAudioBufferTable) -> R) -> Option<R> {
        let table = self.table.as_ref()?;
        let guard = match table.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        Some(f(&guard))
    }

    /// Run a mutable closure against the leased table when valid.
    pub fn with_mut<R>(&self, f: impl FnOnce(&mut FAudioBufferTable) -> R) -> Option<R> {
        let table = self.table.as_ref()?;
        let mut guard = match table.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        Some(f(&mut guard))
    }

    /// Return the leased table early, invalidating all outstanding handles.
    pub fn reset(&mut self) {
        let Some(table) = self.table.take() else {
            return;
        };
        let lease_id = self.lease_id;
        self.lease_id = 0;
        let can_return = {
            let mut guard = match table.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if !guard.from_pool || lease_id == 0 || guard.get_table_id() != lease_id {
                false
            } else {
                guard.clear_table_id();
                guard.release_all_row_samples();
                guard.release_poisoned_samples();
                guard.publish_counters();
                true
            }
        };
        if can_return {
            let mut free = match table_pool_free_list().lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            free.push(table);
        }
    }
}

impl Drop for FAudioBufferTableRef {
    /// Return the leased table to the pool when the lease wrapper drops.
    fn drop(&mut self) {
        self.reset();
    }
}
