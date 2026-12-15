/// First-in first-out audio sample block buffer with rollover inspection.
pub struct FAlignedBlockBuffer {
    internal_buffer: Vec<f32>,
    rollover_buffer: Vec<f32>,
    sample_capacity: i32,
    max_num_inspect_samples: i32,
    write_count: i32,
    write_pos: i32,
    read_pos: i32,
    float_alignment: i32,
}

impl Default for FAlignedBlockBuffer {
    /// Create the default audio block buffer.
    fn default() -> Self {
        Self::new(8192, 1024, 16)
    }
}

impl FAlignedBlockBuffer {
    /// Create an audio block buffer with a sample capacity and inspect limit.
    pub fn new(
        in_sample_capacity: i32,
        in_max_num_inspect_samples: i32,
        in_byte_alignment: u32,
    ) -> Self {
        let float_alignment = (in_byte_alignment / 4).max(1) as i32;
        let mut sample_capacity = in_sample_capacity.max(0);
        while sample_capacity % float_alignment != 0 {
            sample_capacity += 1;
        }
        let max_storage = i32::MAX / 4;
        let mut max_num_inspect_samples = in_max_num_inspect_samples.max(0).min(max_storage);
        sample_capacity = sample_capacity.min(max_storage);
        if max_num_inspect_samples > sample_capacity {
            sample_capacity = max_num_inspect_samples;
        }
        if max_num_inspect_samples < 0 {
            max_num_inspect_samples = 0;
        }
        Self {
            internal_buffer: vec![0.0; sample_capacity as usize],
            rollover_buffer: vec![0.0; max_num_inspect_samples as usize],
            sample_capacity,
            max_num_inspect_samples,
            write_count: 0,
            write_pos: 0,
            read_pos: 0,
            float_alignment,
        }
    }

    /// Return the maximum sample capacity of the buffer.
    pub fn get_sample_capacity(&self) -> i32 {
        self.sample_capacity
    }

    /// Return the number of samples currently available.
    pub fn get_num_available(&self) -> i32 {
        self.write_count
    }

    /// Append zero samples, honoring capacity limits.
    pub fn add_zeros(&mut self, in_num: i32) {
        let accepted = self.check_num_and_increment_write_count(in_num);
        if accepted <= 0 || self.sample_capacity <= 0 {
            return;
        }
        let capacity = self.sample_capacity;
        let first = (capacity - self.write_pos).min(accepted);
        for sample in self
            .internal_buffer
            .iter_mut()
            .skip(self.write_pos as usize)
            .take(first as usize)
        {
            *sample = 0.0;
        }
        let remaining = accepted - first;
        if remaining > 0 {
            for sample in self.internal_buffer.iter_mut().take(remaining as usize) {
                *sample = 0.0;
            }
        }
        self.write_pos = (self.write_pos + accepted) % capacity;
    }

    /// Append samples, honoring capacity limits and input length.
    pub fn add_samples(&mut self, in_samples: &[f32], in_num: i32) {
        let requested = in_num.max(0).min(in_samples.len() as i32);
        let accepted = self.check_num_and_increment_write_count(requested);
        if accepted <= 0 || self.sample_capacity <= 0 {
            return;
        }
        let capacity = self.sample_capacity as usize;
        let first = (self.sample_capacity - self.write_pos).min(accepted) as usize;
        let write_start = self.write_pos as usize;
        for (index, sample) in in_samples.iter().take(first).enumerate() {
            if let Some(destination) = self.internal_buffer.get_mut(write_start + index) {
                *destination = *sample;
            }
        }
        let remaining = accepted as usize - first;
        for (index, sample) in in_samples.iter().skip(first).take(remaining).enumerate() {
            if let Some(destination) = self.internal_buffer.get_mut(index) {
                *destination = *sample;
            }
        }
        self.write_pos = ((write_start + accepted as usize) % capacity) as i32;
    }

    /// Remove samples from the buffer, resetting gracefully on underflow.
    pub fn remove_samples(&mut self, in_num: i32) {
        assert!(
            in_num % self.float_alignment == 0,
            "InNum must be divisible by alignment"
        );
        self.write_count -= in_num;
        if self.write_count < 0 {
            self.write_count = 0;
            self.read_pos = 0;
            return;
        }
        if self.sample_capacity > 0 {
            self.read_pos = (self.read_pos + in_num) % self.sample_capacity;
        }
    }

    /// Inspect samples without removing them, returning a copied contiguous range.
    pub fn inspect_samples(&mut self, in_num: i32, in_offset: i32) -> Vec<f32> {
        assert!(
            in_offset % self.float_alignment == 0,
            "InOffset must be divisible by alignment"
        );
        if in_num < 1 {
            return Vec::new();
        }
        if in_num > self.max_num_inspect_samples {
            self.set_max_num_inspect_samples(in_num);
        }
        if in_offset < 0 || in_num + in_offset > self.write_count || self.sample_capacity <= 0 {
            return Vec::new();
        }
        let capacity = self.sample_capacity as usize;
        let start_pos = ((self.read_pos + in_offset) as usize) % capacity;
        let mut result = Vec::with_capacity(in_num as usize);
        let first = (capacity - start_pos).min(in_num as usize);
        if let Some(slice) = self.internal_buffer.get(start_pos..start_pos + first) {
            result.extend_from_slice(slice);
        }
        let remaining = in_num as usize - first;
        if remaining > 0
            && let Some(slice) = self.internal_buffer.get(..remaining)
        {
            result.extend_from_slice(slice);
        }
        result
    }

    /// Clear all samples and cursor positions.
    pub fn clear_samples(&mut self) {
        self.internal_buffer.fill(0.0);
        self.rollover_buffer.fill(0.0);
        self.read_pos = 0;
        self.write_pos = 0;
        self.write_count = 0;
    }

    /// Return the maximum number of samples that can be inspected.
    pub fn get_max_num_inspect_samples(&self) -> i32 {
        self.max_num_inspect_samples
    }

    /// Set the maximum number of samples that can be inspected.
    pub fn set_max_num_inspect_samples(&mut self, in_max: i32) {
        let in_max = in_max.max(0);
        if in_max > self.max_num_inspect_samples {
            self.rollover_buffer.resize(in_max as usize, 0.0);
        }
        self.max_num_inspect_samples = in_max;
    }

    /// Clamp a write count and return the number of accepted samples.
    fn check_num_and_increment_write_count(&mut self, in_num: i32) -> i32 {
        let remaining = (self.sample_capacity - self.write_count).max(0);
        let accepted = in_num.max(0).min(self.sample_capacity).min(remaining);
        self.write_count += accepted;
        accepted
    }
}
