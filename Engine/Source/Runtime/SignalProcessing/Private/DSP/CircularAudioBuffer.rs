use std::sync::Mutex;

#[derive(Clone)]
struct TCircularAudioBufferInner<T> {
    buffer: Vec<T>,
    capacity: u32,
    read_counter: u32,
    write_counter: u32,
}

/// Thread-safe circular audio buffer supporting bulk push and pop operations.
pub struct TCircularAudioBuffer<T> {
    inner: Mutex<TCircularAudioBufferInner<T>>,
}

impl<T: Clone + Default> Default for TCircularAudioBuffer<T> {
    /// Create an empty circular buffer.
    fn default() -> Self {
        Self::new(0)
    }
}

impl<T: Clone + Default> Clone for TCircularAudioBuffer<T> {
    /// Copy the current buffer contents and cursor positions.
    fn clone(&self) -> Self {
        let inner = match self.inner.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        Self {
            inner: Mutex::new(inner),
        }
    }
}

impl<T: Clone + Default> TCircularAudioBuffer<T> {
    /// Create a circular buffer with the requested usable capacity.
    pub fn new(in_capacity: u32) -> Self {
        let buffer = Self {
            inner: Mutex::new(TCircularAudioBufferInner {
                buffer: Vec::new(),
                capacity: 0,
                read_counter: 0,
                write_counter: 0,
            }),
        };
        buffer.set_capacity(in_capacity);
        buffer
    }

    /// Reset the buffer contents and set a new usable capacity.
    pub fn reset(&self, in_capacity: u32) {
        self.set_capacity(in_capacity);
    }

    /// Clear the buffer cursor positions and sample storage.
    pub fn empty(&self) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        inner.read_counter = 0;
        inner.write_counter = 0;
        for sample in &mut inner.buffer {
            *sample = T::default();
        }
    }

    /// Allocate storage for a new usable capacity and reset both cursors.
    pub fn set_capacity(&self, in_capacity: u32) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        inner.capacity = in_capacity.saturating_add(1);
        inner.read_counter = 0;
        inner.write_counter = 0;
        let capacity = inner.capacity as usize;
        inner.buffer.clear();
        inner.buffer.resize(capacity, T::default());
    }

    /// Ensure the buffer has at least the requested usability capacity.
    pub fn reserve(&self, in_minimum_capacity: u32, b_retain_existing_samples: bool) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if inner.capacity <= in_minimum_capacity {
            let new_capacity = in_minimum_capacity.saturating_add(1);
            inner.buffer.resize(new_capacity as usize, T::default());
            inner.capacity = new_capacity;
        }
        if !b_retain_existing_samples {
            inner.read_counter = 0;
            inner.write_counter = 0;
        }
    }

    /// Push as many samples as fit and return the number written.
    pub fn push_slice(&self, in_buffer: &[T]) -> usize {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let num_to_copy = in_buffer.len().min(remainder_inner(&inner) as usize);
        let capacity = inner.capacity.max(1) as usize;
        for item in in_buffer.iter().take(num_to_copy) {
            let write_index = inner.write_counter as usize;
            if write_index < inner.buffer.len() {
                inner.buffer[write_index] = item.clone();
            }
            inner.write_counter = ((write_index + 1) % capacity) as u32;
        }
        num_to_copy
    }

    /// Push a block of zero/default samples and return the number written.
    pub fn push_zeros(&self, num_samples_of_zeros: u32) -> usize {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let num_to_zero = (num_samples_of_zeros as usize).min(remainder_inner(&inner) as usize);
        let capacity = inner.capacity.max(1) as usize;
        for _ in 0..num_to_zero {
            let write_index = inner.write_counter as usize;
            if write_index < inner.buffer.len() {
                inner.buffer[write_index] = T::default();
            }
            inner.write_counter = ((write_index + 1) % capacity) as u32;
        }
        num_to_zero
    }

    /// Push one sample and return whether it fit.
    pub fn push(&self, in_element: T) -> bool {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if remainder_inner(&inner) == 0 {
            return false;
        }
        let capacity = inner.capacity.max(1) as usize;
        let write_index = inner.write_counter as usize;
        if write_index >= inner.buffer.len() {
            return false;
        }
        inner.buffer[write_index] = in_element;
        inner.write_counter = ((write_index + 1) % capacity) as u32;
        true
    }

    /// Copy samples out without advancing the read cursor.
    pub fn peek_slice(&self, out_buffer: &mut [T]) -> usize {
        let inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let num_to_copy = out_buffer.len().min(num_inner(&inner) as usize);
        let capacity = inner.capacity.max(1) as usize;
        let mut read_index = inner.read_counter as usize;
        for slot in out_buffer.iter_mut().take(num_to_copy) {
            if read_index < inner.buffer.len() {
                *slot = inner.buffer[read_index].clone();
            }
            read_index = (read_index + 1) % capacity;
        }
        num_to_copy
    }

    /// Return the next sample without advancing the read cursor.
    pub fn peek(&self) -> Option<T> {
        let inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if num_inner(&inner) == 0 {
            return None;
        }
        inner.buffer.get(inner.read_counter as usize).cloned()
    }

    /// Pop samples into the output slice and advance the read cursor.
    pub fn pop_slice(&self, out_buffer: &mut [T]) -> usize {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let num_to_copy = out_buffer.len().min(num_inner(&inner) as usize);
        let capacity = inner.capacity.max(1) as usize;
        let mut read_index = inner.read_counter as usize;
        for slot in out_buffer.iter_mut().take(num_to_copy) {
            if read_index < inner.buffer.len() {
                *slot = inner.buffer[read_index].clone();
            }
            read_index = (read_index + 1) % capacity;
        }
        inner.read_counter = ((inner.read_counter as usize + num_to_copy) % capacity) as u32;
        num_to_copy
    }

    /// Discard up to the requested number of readings and return the count dropped.
    pub fn pop_count(&self, num_samples: u32) -> usize {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let num_to_read = (num_samples as usize).min(num_inner(&inner) as usize);
        let capacity = inner.capacity.max(1) as usize;
        inner.read_counter = ((inner.read_counter as usize + num_to_read) % capacity) as u32;
        num_to_read
    }

    /// Pop one sample and advance the read cursor.
    pub fn pop(&self) -> Option<T> {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if num_inner(&inner) == 0 {
            return None;
        }
        let read_index = inner.read_counter as usize;
        let value = inner.buffer.get(read_index).cloned();
        let capacity = inner.capacity.max(1) as usize;
        inner.read_counter = ((read_index + 1) % capacity) as u32;
        value
    }

    /// Retain only the requested number of samples at the oldest or newest end.
    pub fn set_num(&self, num_samples: u32, b_retain_oldest_samples: bool) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if num_samples >= inner.capacity {
            return;
        }
        let capacity = inner.capacity as i64;
        if b_retain_oldest_samples {
            inner.write_counter = ((inner.read_counter + num_samples) as i64 % capacity) as u32;
        } else {
            let mut read_counter_num = inner.write_counter as i64 - num_samples as i64;
            if read_counter_num < 0 {
                read_counter_num += capacity;
            }
            inner.read_counter = read_counter_num as u32;
        }
    }

    /// Return the number of samples currently stored.
    pub fn num(&self) -> u32 {
        let inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        num_inner(&inner)
    }

    /// Return the current internal capacity including the sentinel slot.
    pub fn get_capacity(&self) -> u32 {
        let inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        inner.capacity
    }

    /// Return the number of additional samples that can be pushed.
    pub fn remainder(&self) -> u32 {
        let inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        remainder_inner(&inner)
    }
}

/// Compute the stored sample count for one buffer state.
fn num_inner<T>(inner: &TCircularAudioBufferInner<T>) -> u32 {
    if inner.write_counter >= inner.read_counter {
        inner.write_counter - inner.read_counter
    } else {
        inner.capacity - inner.read_counter + inner.write_counter
    }
}

/// Compute the remaining push space for one buffer state.
fn remainder_inner<T>(inner: &TCircularAudioBufferInner<T>) -> u32 {
    inner
        .capacity
        .saturating_sub(num_inner(inner))
        .saturating_sub(1)
}
