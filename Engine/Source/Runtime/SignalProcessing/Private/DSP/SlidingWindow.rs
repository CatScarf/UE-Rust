/// Sliding window state that retains samples needed by future windows.
#[derive(Clone, Debug)]
pub struct TSlidingBuffer<T> {
    num_window_samples: i32,
    num_hop_samples: i32,
    storage_buffer: Vec<T>,
    num_underflow_samples: i32,
}

impl<T: Clone> Default for TSlidingBuffer<T> {
    /// Create a one-sample window buffer.
    fn default() -> Self {
        Self::new(1, 1)
    }
}

impl<T: Clone> TSlidingBuffer<T> {
    /// Create a sliding buffer with a window and hop size.
    pub fn new(in_num_window_samples: i32, in_num_hop_samples: i32) -> Self {
        assert!(in_num_window_samples >= 1, "Window size must be positive");
        assert!(in_num_hop_samples >= 1, "Hop size must be positive");
        Self {
            num_window_samples: in_num_window_samples,
            num_hop_samples: in_num_hop_samples,
            storage_buffer: Vec::new(),
            num_underflow_samples: 0,
        }
    }

    /// Return the number of samples in one window.
    pub fn get_num_window_samples(&self) -> i32 {
        self.num_window_samples
    }

    /// Return the number of samples between adjacent windows.
    pub fn get_num_hop_samples(&self) -> i32 {
        self.num_hop_samples
    }

    /// Return the number of underflow samples awaiting a future window.
    pub fn get_num_underflow_samples(&self) -> i32 {
        self.num_underflow_samples
    }

    /// Return the samples retained for future windows.
    pub fn get_storage(&self) -> &[T] {
        &self.storage_buffer
    }

    /// Store the samples from this input that future windows will still need.
    pub fn store_for_future_windows(&mut self, in_buffer: &[T]) {
        if self.num_underflow_samples > 0 {
            let underflow = self.num_underflow_samples as usize;
            if self.storage_buffer.len() > underflow {
                self.storage_buffer.drain(..underflow);
                self.num_underflow_samples = 0;
            } else {
                self.num_underflow_samples -= self.storage_buffer.len() as i32;
                self.storage_buffer.clear();
            }
        }
        let num_samples =
            in_buffer.len() as i32 + self.storage_buffer.len() as i32 - self.num_underflow_samples;
        if num_samples < 0 {
            self.num_underflow_samples -= in_buffer.len() as i32;
        } else if num_samples < self.num_window_samples {
            let num_to_copy = num_samples - self.storage_buffer.len() as i32;
            let in_buffer_index = in_buffer.len() as i32 - num_to_copy;
            if num_to_copy > 0 && in_buffer_index >= 0 {
                let start = in_buffer_index as usize;
                let end = (start + num_to_copy as usize).min(in_buffer.len());
                self.storage_buffer
                    .extend_from_slice(&in_buffer[start..end]);
            }
            self.num_underflow_samples = 0;
        } else {
            let num_windows_generated =
                (num_samples - self.num_window_samples) / self.num_hop_samples + 1;
            let num_remaining_samples = num_samples - num_windows_generated * self.num_hop_samples;
            if num_remaining_samples > in_buffer.len() as i32 {
                let num_to_keep = num_remaining_samples - in_buffer.len() as i32;
                let num_to_remove = self.storage_buffer.len() as i32 - num_to_keep;
                if num_to_remove > 0 {
                    let remove_count = (num_to_remove as usize).min(self.storage_buffer.len());
                    self.storage_buffer.drain(..remove_count);
                }
                self.storage_buffer.extend_from_slice(in_buffer);
            } else if num_remaining_samples > 0 {
                self.storage_buffer.clear();
                let new_index = in_buffer.len() as i32 - num_remaining_samples;
                if new_index >= 0 {
                    self.storage_buffer
                        .extend_from_slice(&in_buffer[new_index as usize..]);
                }
            } else {
                self.num_underflow_samples = -num_remaining_samples;
                self.storage_buffer.clear();
            }
        }
    }

    /// Clear stored samples and underflow state.
    pub fn reset(&mut self) {
        self.storage_buffer.clear();
        self.num_underflow_samples = 0;
    }
}

/// Iterator over windows formed from retained and newly supplied samples.
pub struct TSlidingWindowIterator<'a, T> {
    storage_buffer: Vec<T>,
    new_buffer: &'a [T],
    num_window_samples: i32,
    num_hop_samples: i32,
    max_read_index: i32,
    read_index: i32,
}

impl<T: Clone + Default> TSlidingWindowIterator<'_, T> {
    /// Return the current read index or None at the end marker.
    pub fn get_read_index(&self) -> Option<i32> {
        (self.read_index >= 0).then_some(self.read_index)
    }
}

impl<T: Clone + Default> Iterator for TSlidingWindowIterator<'_, T> {
    type Item = Vec<T>;

    /// Produce the next zero-padded sliding window.
    fn next(&mut self) -> Option<Self::Item> {
        if self.read_index < 0 || self.read_index > self.max_read_index {
            return None;
        }
        let window_len = self.num_window_samples.max(0) as usize;
        let mut window = vec![T::default(); window_len];
        let read_index = self.read_index as usize;
        let mut samples_filled = 0usize;
        if read_index < self.storage_buffer.len() {
            let samples_to_copy = (self.storage_buffer.len() - read_index).min(window_len);
            window[..samples_to_copy]
                .clone_from_slice(&self.storage_buffer[read_index..read_index + samples_to_copy]);
            samples_filled += samples_to_copy;
        }
        if samples_filled < window_len {
            let new_buffer_index =
                read_index as i32 - self.storage_buffer.len() as i32 + samples_filled as i32;
            if new_buffer_index >= 0 {
                let new_index = new_buffer_index as usize;
                if new_index < self.new_buffer.len() {
                    let samples_to_copy =
                        (window_len - samples_filled).min(self.new_buffer.len() - new_index);
                    window[samples_filled..samples_filled + samples_to_copy]
                        .clone_from_slice(&self.new_buffer[new_index..new_index + samples_to_copy]);
                }
            }
        }
        self.read_index += self.num_hop_samples;
        if self.read_index > self.max_read_index {
            self.read_index = -1;
        }
        Some(window)
    }
}

/// A view of retained and new samples that yields sliding windows.
pub struct TSlidingWindow<'a, T> {
    storage_buffer: Vec<T>,
    new_buffer: &'a [T],
    num_window_samples: i32,
    num_hop_samples: i32,
    num_underflow_samples: i32,
    max_read_index: i32,
}

impl<'a, T: Clone> TSlidingWindow<'a, T> {
    /// Create a sliding window over retained and newly supplied samples.
    pub fn new(
        in_sliding_buffer: &TSlidingBuffer<T>,
        in_new_buffer: &'a [T],
        b_do_flush: bool,
    ) -> Self {
        let storage_buffer = in_sliding_buffer.storage_buffer.clone();
        let num_window_samples = in_sliding_buffer.num_window_samples;
        let num_hop_samples = in_sliding_buffer.num_hop_samples;
        let num_underflow_samples = in_sliding_buffer.num_underflow_samples;
        let mut num_samples = in_new_buffer.len() as i32 + storage_buffer.len() as i32;
        if b_do_flush && num_samples > 0 {
            let mut num_zero_pad = 0;
            if num_samples < num_window_samples {
                num_zero_pad = num_window_samples - num_samples;
            } else {
                let num_windows_generated =
                    (num_samples - num_window_samples - num_underflow_samples) / num_hop_samples
                        + 1;
                let num_remaining = num_samples - num_windows_generated * num_hop_samples;
                if num_remaining > 0 {
                    num_zero_pad = num_window_samples - num_remaining;
                }
            }
            num_samples += num_zero_pad;
        }
        let mut max_read_index = num_samples - num_window_samples;
        if max_read_index < 0 {
            max_read_index = -1;
        }
        Self {
            storage_buffer,
            new_buffer: in_new_buffer,
            num_window_samples,
            num_hop_samples,
            num_underflow_samples,
            max_read_index,
        }
    }

    /// Return an iterator over all windows covered by this view.
    pub fn windows(&self) -> TSlidingWindowIterator<'_, T> {
        let read_index = if self.max_read_index < 0 {
            -1
        } else {
            self.num_underflow_samples
        };
        TSlidingWindowIterator {
            storage_buffer: self.storage_buffer.clone(),
            new_buffer: self.new_buffer,
            num_window_samples: self.num_window_samples,
            num_hop_samples: self.num_hop_samples,
            max_read_index: self.max_read_index,
            read_index,
        }
    }
}
