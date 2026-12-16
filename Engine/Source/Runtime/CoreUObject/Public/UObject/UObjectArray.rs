use slotmap::{DefaultKey, SlotMap};
use std::sync::atomic::{AtomicI32, Ordering};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct FObjectHandle(DefaultKey);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FWeakObjectPtr {
    handle: FObjectHandle,
    serial_number: i32,
}

struct FUObjectItem<T> {
    object: T,
    serial_number: AtomicI32,
}

#[derive(Debug, thiserror::Error)]
pub enum EObjectArrayError {
    #[error("Invalid object pool limit {0}")]
    InvalidLimit(usize),
    #[error("Object limit {0} reached")]
    Exhausted(usize),
    #[error("Free stale object {0:?}")]
    Stale(FObjectHandle),
}

pub struct FUObjectArray<T> {
    objects: SlotMap<DefaultKey, FUObjectItem<T>>,
    primary_serial_number: AtomicI32,
    max_objects: usize,
}

impl<T> FUObjectArray<T> {
    const START_SERIAL_NUMBER: i32 = 1000;

    /// Reserve the configured pool without assigning a serial to every object.
    pub fn allocate_object_pool(
        max_objects: usize,
        preallocate: bool,
    ) -> Result<Self, EObjectArrayError> {
        if max_objects == 0 || max_objects > i32::MAX as usize {
            return Err(EObjectArrayError::InvalidLimit(max_objects));
        }
        let capacity = if preallocate { max_objects } else { 0 };
        Ok(Self {
            objects: SlotMap::with_capacity(capacity),
            primary_serial_number: AtomicI32::new(Self::START_SERIAL_NUMBER),
            max_objects,
        })
    }

    /// Assign a fresh generation when reusing the most recently released slot.
    pub fn allocate_uobject_index(
        &mut self,
        object: T,
    ) -> Result<FObjectHandle, EObjectArrayError> {
        if self.objects.len() >= self.max_objects {
            return Err(EObjectArrayError::Exhausted(self.max_objects));
        }
        Ok(FObjectHandle(self.objects.insert(FUObjectItem {
            object,
            serial_number: AtomicI32::new(0),
        })))
    }

    /// Remove only an object whose slot and generation still match.
    pub fn free_uobject_index(&mut self, handle: FObjectHandle) -> Result<T, EObjectArrayError> {
        self.objects
            .remove(handle.0)
            .map(|item| item.object)
            .ok_or(EObjectArrayError::Stale(handle))
    }

    /// Borrow the payload for the current generation.
    pub fn get(&self, handle: FObjectHandle) -> Option<&T> {
        self.objects.get(handle.0).map(|item| &item.object)
    }

    /// Mutate the payload while the object table is exclusively borrowed.
    pub fn get_mut(&mut self, handle: FObjectHandle) -> Option<&mut T> {
        self.objects.get_mut(handle.0).map(|item| &mut item.object)
    }

    /// Allocate one lazy weak serial, accepting the winning value from concurrent readers.
    pub fn allocate_serial_number(&self, handle: FObjectHandle) -> Result<i32, String> {
        let item = self
            .objects
            .get(handle.0)
            .ok_or_else(|| format!("Missing object {handle:?}"))?;
        let serial = item.serial_number.load(Ordering::Relaxed);
        if serial != 0 {
            return Ok(serial);
        }
        let next = self
            .primary_serial_number
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .map_err(|e| format!("Object serial number exhausted at {e}"))?
            + 1;
        match item
            .serial_number
            .compare_exchange(0, next, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => Ok(next),
            Err(winner) => Ok(winner),
        }
    }

    /// Invalidate all existing weak references without releasing the object index.
    pub fn reset_serial_number(&mut self, handle: FObjectHandle) -> Result<(), String> {
        let item = self
            .objects
            .get_mut(handle.0)
            .ok_or_else(|| format!("Reset stale object {handle:?}"))?;
        *item.serial_number.get_mut() = 0;
        Ok(())
    }

    /// Capture the object identity independently of its future storage address.
    pub fn weak(&self, handle: FObjectHandle) -> Result<FWeakObjectPtr, String> {
        let serial_number = self
            .allocate_serial_number(handle)
            .map_err(|e| format!("Create weak reference: {e}"))?;
        Ok(FWeakObjectPtr {
            handle,
            serial_number,
        })
    }

    /// Reject references invalidated by either a serial reset or slot recycling.
    pub fn resolve(&self, weak: FWeakObjectPtr) -> Option<&T> {
        let item = self.objects.get(weak.handle.0)?;
        (item.serial_number.load(Ordering::Relaxed) == weak.serial_number).then_some(&item.object)
    }

    /// Visit occupied slots in object-index order.
    pub fn iter(&self) -> impl Iterator<Item = (FObjectHandle, &T)> {
        self.objects
            .iter()
            .map(|(key, item)| (FObjectHandle(key), &item.object))
    }
}
