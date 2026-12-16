/// Header words per `(frame, emitter)` entry matching `FrameDataSizeInInts = 4`.
pub const SIM_CACHE_GPU_FRAME_HEADER_WORDS: usize = 4;

/// Single emitter frame's raw byte buffers packed into GPU sim-cache memory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSimCacheGpuEmitterFrameInput {
    pub num_instances: u32,
    pub int32_data: Vec<u8>,
    pub float_data: Vec<u8>,
    pub half_data: Vec<u8>,
}

/// Single frame of emitter buffers packed into `FNiagaraSimCacheGpuResource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSimCacheGpuFrameInput {
    pub emitter_data: Vec<FSimCacheGpuEmitterFrameInput>,
}

/// Decoded header for one `(frame, emitter)` slot inside the packed `u32` GPU buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FSimCacheGpuFrameHeader {
    pub num_instances: u32,
    pub int_data_offset_words: u32,
    pub float_data_offset_words: u32,
    pub half_data_offset_words: u32,
}

/// Packed GPU `PF_R32_UINT` sim-cache buffer matching UE `FNiagaraSimCacheGpuResource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimCacheGpuResource {
    pub num_frames: u32,
    pub num_emitters: u32,
    pub gpu_cache_data: Vec<u32>,
}

impl FNiagaraSimCacheGpuResource {
    /// Pack sim-cache frames into a single flat `u32` GPU buffer matching `BuildResource`.
    pub fn build_resource(&mut self, frames: &[FSimCacheGpuFrameInput]) {
        self.num_frames = frames.len() as u32;
        self.num_emitters = frames.first().map_or(0, |f| f.emitter_data.len() as u32);
        let header_words = (self.num_frames as usize)
            * (self.num_emitters as usize)
            * SIM_CACHE_GPU_FRAME_HEADER_WORDS;

        let mut required_words = header_words;
        for frame in frames {
            for emitter in &frame.emitter_data {
                required_words += emitter.int32_data.len().div_ceil(4);
                required_words += emitter.float_data.len().div_ceil(4);
                required_words += emitter.half_data.len().div_ceil(4);
            }
        }

        let mut data = vec![0u32; required_words];
        let mut cur_hdr = 0usize;
        let mut cur_data = header_words;

        for frame in frames {
            for emitter in &frame.emitter_data {
                data[cur_hdr] = emitter.num_instances;
                cur_hdr += 1;

                data[cur_hdr] = cur_data as u32;
                cur_hdr += 1;
                cur_data = write_bytes_as_u32_words(&mut data, cur_data, &emitter.int32_data);

                data[cur_hdr] = cur_data as u32;
                cur_hdr += 1;
                cur_data = write_bytes_as_u32_words(&mut data, cur_data, &emitter.float_data);

                data[cur_hdr] = cur_data as u32;
                cur_hdr += 1;
                cur_data = write_bytes_as_u32_words(&mut data, cur_data, &emitter.half_data);
            }
        }
        self.gpu_cache_data = data;
    }

    /// Decode the 4-word header for `(frame_index, emitter_index)`.
    pub fn read_frame_header(
        &self,
        frame_index: usize,
        emitter_index: usize,
    ) -> Option<FSimCacheGpuFrameHeader> {
        if frame_index >= self.num_frames as usize || emitter_index >= self.num_emitters as usize {
            return None;
        }
        let base = (frame_index * self.num_emitters as usize + emitter_index)
            * SIM_CACHE_GPU_FRAME_HEADER_WORDS;
        if base + SIM_CACHE_GPU_FRAME_HEADER_WORDS > self.gpu_cache_data.len() {
            return None;
        }
        Some(FSimCacheGpuFrameHeader {
            num_instances: self.gpu_cache_data[base],
            int_data_offset_words: self.gpu_cache_data[base + 1],
            float_data_offset_words: self.gpu_cache_data[base + 2],
            half_data_offset_words: self.gpu_cache_data[base + 3],
        })
    }

    /// Return buffer byte size (`SimCacheBuffer.NumBytes`).
    pub fn num_bytes(&self) -> usize {
        self.gpu_cache_data.len() * std::mem::size_of::<u32>()
    }
}

/// Copy little-endian byte payload into 32-bit words and return the advanced word offset.
fn write_bytes_as_u32_words(dst: &mut [u32], start_word: usize, src: &[u8]) -> usize {
    if src.is_empty() {
        return start_word;
    }
    let words = src.len().div_ceil(4);
    for w in 0..words {
        let base = w * 4;
        let b0 = src.get(base).copied().unwrap_or(0);
        let b1 = src.get(base + 1).copied().unwrap_or(0);
        let b2 = src.get(base + 2).copied().unwrap_or(0);
        let b3 = src.get(base + 3).copied().unwrap_or(0);
        dst[start_word + w] = u32::from_le_bytes([b0, b1, b2, b3]);
    }
    start_word + words
}
