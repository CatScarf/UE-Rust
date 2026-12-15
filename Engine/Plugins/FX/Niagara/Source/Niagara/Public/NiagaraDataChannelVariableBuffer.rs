/// Byte-addressed data channel variable buffer with previous-frame storage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDataChannelVariableBuffer {
    data: Vec<u8>,
    prev_data: Vec<u8>,
    size: i32,
}

impl FNiagaraDataChannelVariableBuffer {
    /// Create an empty variable buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the byte size of one element.
    pub fn init_with_size(&mut self, in_size: i32) {
        self.size = in_size.max(0);
    }

    /// Release both current and previous frame storage.
    pub fn empty(&mut self) {
        self.prev_data = Vec::new();
        self.data = Vec::new();
    }

    /// Clear both current and previous frame storage while retaining capacity.
    pub fn reset(&mut self) {
        self.prev_data.clear();
        self.data.clear();
    }

    /// Advance the buffer to a new frame, optionally retaining the previous data.
    pub fn begin_frame(&mut self, b_keep_previous: bool) {
        if b_keep_previous {
            std::mem::swap(&mut self.data, &mut self.prev_data);
        }
        self.data.clear();
    }

    /// Write one element's bytes at the requested index.
    pub fn write_bytes(&mut self, index: i32, in_data: &[u8]) -> bool {
        if index < 0 || index >= self.num() || in_data.len() != self.size as usize {
            return false;
        }
        let start = index as usize * self.size as usize;
        self.data[start..start + in_data.len()].copy_from_slice(in_data);
        true
    }

    /// Read one element's bytes from the current or previous frame.
    pub fn read_bytes(&self, index: i32, out_data: &mut [u8], b_previous_frame_data: bool) -> bool {
        let num_elems = if b_previous_frame_data {
            self.prev_num()
        } else {
            self.num()
        };
        if index < 0 || index >= num_elems || out_data.len() != self.size as usize {
            out_data.fill(0);
            return false;
        }
        let source = if b_previous_frame_data {
            &self.prev_data
        } else {
            &self.data
        };
        let start = index as usize * self.size.max(0) as usize;
        out_data.copy_from_slice(&source[start..start + out_data.len()]);
        true
    }

    /// Resize the current frame storage to a number of elements.
    pub fn set_num(&mut self, num: i32) {
        let bytes = num.max(0) as usize * self.size.max(0) as usize;
        self.data.resize(bytes, 0);
    }

    /// Reserve space for a number of elements.
    pub fn reserve(&mut self, num: i32) {
        let bytes = num.max(0) as usize * self.size.max(0) as usize;
        self.data.reserve(bytes);
    }

    /// Return the current element count.
    pub fn num(&self) -> i32 {
        if self.size <= 0 {
            0
        } else {
            self.data.len() as i32 / self.size
        }
    }

    /// Return the previous frame element count.
    pub fn prev_num(&self) -> i32 {
        if self.size <= 0 {
            0
        } else {
            self.prev_data.len() as i32 / self.size
        }
    }

    /// Return the byte size of one element.
    pub fn get_element_size(&self) -> i32 {
        self.size
    }

    /// Return the current frame storage.
    pub fn get_data(&self) -> &[u8] {
        &self.data
    }

    /// Return the previous frame storage.
    pub fn get_prev_data(&self) -> &[u8] {
        &self.prev_data
    }
}
