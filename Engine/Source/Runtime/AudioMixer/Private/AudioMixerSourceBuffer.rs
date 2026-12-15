use std::collections::VecDeque;

/// Number of mono samples submitted per raw PCM buffer.
pub const MONO_PCM_BUFFER_SAMPLES: usize = 1024;
/// Infinite loop marker used by the raw PCM buffer.
pub const LOOP_FOREVER: i32 = -1;

/// Looping mode chosen for a source buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum ELoopingMode {
    #[default]
    LOOP_Never,
    LOOP_OnEnd,
    LOOP_Child,
    LOOP_Recurse,
}

/// Raw little-endian int16 PCM buffer with cursor and loop state.
#[derive(Clone, Debug, Default)]
pub struct FRawPCMDataBuffer {
    pub data: Vec<i16>,
    pub data_size: u32,
    pub loop_count: i32,
    pub current_sample: u32,
    pub num_samples: u32,
}

impl FRawPCMDataBuffer {
    /// Decode the next block into floats, looping or zero-filling as needed.
    pub fn get_next_buffer(
        &mut self,
        out_source_buffer: &mut [f32],
        num_samples_to_get: u32,
    ) -> bool {
        if self.loop_count == LOOP_FOREVER {
            let mut is_finished_or_looped = false;
            for sample in 0..num_samples_to_get as usize {
                if let Some(output) = out_source_buffer.get_mut(sample) {
                    *output = self
                        .data
                        .get(self.current_sample as usize)
                        .copied()
                        .unwrap_or(0) as f32
                        / 32768.0;
                }
                self.current_sample += 1;
                if self.current_sample >= self.num_samples {
                    self.current_sample = 0;
                    is_finished_or_looped = true;
                }
            }
            return is_finished_or_looped;
        }
        if self.current_sample < self.num_samples {
            let mut sample = 0usize;
            while sample < num_samples_to_get as usize && self.current_sample < self.num_samples {
                if let Some(output) = out_source_buffer.get_mut(sample) {
                    *output = self
                        .data
                        .get(self.current_sample as usize)
                        .copied()
                        .unwrap_or(0) as f32
                        / 32768.0;
                }
                sample += 1;
                self.current_sample += 1;
            }
            for output in out_source_buffer
                .iter_mut()
                .skip(sample)
                .take(num_samples_to_get as usize - sample)
            {
                *output = 0.0;
            }
        } else {
            out_source_buffer.fill(0.0);
        }
        self.current_sample >= self.num_samples
    }

    /// Return whether the raw buffer reached its end.
    pub fn is_finished(&self) -> bool {
        self.current_sample >= self.num_samples
    }
}

/// Initialization arguments for a mixer source buffer.
#[derive(Clone, Debug, Default)]
pub struct FMixerSourceBufferInitArgs {
    pub audio_device_id: u32,
    pub audio_component_id: u64,
    pub instance_id: u64,
    pub sample_rate: i32,
    pub audio_mixer_num_output_frames: i32,
    pub num_channels: usize,
    pub looping_mode: ELoopingMode,
    pub start_time: f32,
    pub b_is_seeking: bool,
    pub b_force_sync_decode: bool,
    pub b_block_for_chunk_loads: bool,
    pub b_is_preview_sound: bool,
}

/// CPU source buffer holding raw PCM and a queue of decoded blocks.
pub struct FMixerSourceBuffer {
    pub args: FMixerSourceBufferInitArgs,
    pub raw_pcm: FRawPCMDataBuffer,
    pub source_voice_buffers: Vec<Vec<f32>>,
    pub buffer_queue: VecDeque<Vec<f32>>,
    pub num_buffers_queued: usize,
    pub current_buffer: usize,
    pub num_channels: usize,
    pub b_initialized: bool,
    pub b_buffer_finished: bool,
    pub b_played_cached_buffer: bool,
    pub b_is_seeking: bool,
    pub b_loop_callback: bool,
    pub b_procedural: bool,
    pub b_is_bus: bool,
    pub b_force_sync_decode: bool,
    pub b_block_for_chunk_loads: bool,
    pub b_has_error: bool,
    pub relative_render_cost: f32,
    pub wave_name: String,
}

impl Default for FMixerSourceBuffer {
    /// Create an uninitialized source buffer.
    fn default() -> Self {
        Self {
            args: FMixerSourceBufferInitArgs::default(),
            raw_pcm: FRawPCMDataBuffer::default(),
            source_voice_buffers: Vec::new(),
            buffer_queue: VecDeque::new(),
            num_buffers_queued: 0,
            current_buffer: 0,
            num_channels: 0,
            b_initialized: false,
            b_buffer_finished: false,
            b_played_cached_buffer: false,
            b_is_seeking: false,
            b_loop_callback: false,
            b_procedural: false,
            b_is_bus: false,
            b_force_sync_decode: false,
            b_block_for_chunk_loads: false,
            b_has_error: false,
            relative_render_cost: 1.0,
            wave_name: String::new(),
        }
    }
}

impl FMixerSourceBuffer {
    /// Create a source buffer from initialization arguments.
    pub fn new(args: FMixerSourceBufferInitArgs) -> Self {
        Self {
            num_channels: args.num_channels,
            b_is_seeking: args.b_is_seeking,
            b_force_sync_decode: args.b_force_sync_decode,
            b_block_for_chunk_loads: args.b_block_for_chunk_loads,
            args,
            ..Self::default()
        }
    }

    /// Initialize the raw PCM path and queue its initial block.
    pub fn init(&mut self) -> bool {
        if self.b_initialized {
            return true;
        }
        self.b_initialized = true;
        self.raw_pcm.num_samples = self.raw_pcm.data.len() as u32;
        self.raw_pcm.current_sample = 0;
        if self.raw_pcm.data.is_empty() || self.num_channels == 0 {
            self.b_buffer_finished = true;
            return true;
        }
        self.raw_pcm.loop_count = if self.args.looping_mode == ELoopingMode::LOOP_Never {
            0
        } else {
            LOOP_FOREVER
        };
        self.source_voice_buffers.clear();
        self.source_voice_buffers.push(Vec::new());
        self.submit_initial_pcm_buffer();
        true
    }

    /// Replace the raw PCM data.
    pub fn set_pcm_data(&mut self, raw_pcm: FRawPCMDataBuffer) {
        self.raw_pcm = raw_pcm;
    }

    /// Submit the first raw PCM block.
    fn submit_initial_pcm_buffer(&mut self) {
        self.current_buffer = 0;
        self.b_buffer_finished = false;
        self.b_loop_callback = false;
        if self.raw_pcm.data.is_empty() || self.num_channels == 0 {
            self.b_buffer_finished = true;
            return;
        }
        self.submit_raw_pcm_buffer();
        self.current_buffer = 1;
    }

    /// Fill and enqueue one raw PCM block.
    fn submit_raw_pcm_buffer(&mut self) {
        let num_samples = MONO_PCM_BUFFER_SAMPLES * self.num_channels;
        let mut buffer = vec![0.0f32; num_samples];
        let finished = self
            .raw_pcm
            .get_next_buffer(&mut buffer, num_samples as u32);
        if finished {
            if self.raw_pcm.loop_count == LOOP_FOREVER {
                self.b_loop_callback = true;
            } else {
                self.b_buffer_finished = true;
            }
        }
        self.buffer_queue.push_back(buffer);
        self.num_buffers_queued = self.num_buffers_queued.saturating_add(1);
    }

    /// Queue the next raw PCM block when the previous block ended.
    pub fn on_buffer_end(&mut self) {
        if self.b_procedural || self.b_has_error {
            return;
        }
        if self.raw_pcm.data.is_empty() || self.num_channels == 0 {
            self.b_buffer_finished = true;
            return;
        }
        if self.raw_pcm.loop_count != LOOP_FOREVER && self.raw_pcm.is_finished() {
            self.b_buffer_finished = true;
            return;
        }
        self.submit_raw_pcm_buffer();
    }

    /// Return the number of queued source blocks.
    pub fn get_num_buffers_queued(&self) -> i32 {
        self.num_buffers_queued as i32
    }

    /// Pop the next queued source block.
    pub fn get_next_buffer(&mut self) -> Option<Vec<f32>> {
        let buffer = self.buffer_queue.pop_front()?;
        self.num_buffers_queued = self.num_buffers_queued.saturating_sub(1);
        Some(buffer)
    }

    /// Return whether the last submitted block looped.
    pub fn did_buffer_loop(&self) -> bool {
        self.b_loop_callback
    }

    /// Return whether the buffer finished.
    pub fn did_buffer_finish(&self) -> bool {
        self.b_buffer_finished
    }

    /// Return whether the whole source has finished playback.
    pub fn is_end_of_audio(&self) -> bool {
        self.b_buffer_finished && self.num_buffers_queued == 0
    }

    /// Return the unique instance identifier.
    pub fn get_instance_id(&self) -> u64 {
        self.args.instance_id
    }

    /// Return the current relative render cost.
    pub fn get_relative_render_cost(&self) -> f32 {
        self.relative_render_cost
    }

    /// Set the relative render cost.
    pub fn set_relative_render_cost(&mut self, relative_render_cost: f32) {
        self.relative_render_cost = relative_render_cost;
    }

    /// Return the backing wave name.
    pub fn get_wave_name(&self) -> &str {
        &self.wave_name
    }

    /// Clear the backing wave and raw sample data.
    pub fn clear_wave(&mut self) {
        self.wave_name.clear();
        self.raw_pcm = FRawPCMDataBuffer::default();
        self.buffer_queue.clear();
        self.num_buffers_queued = 0;
        self.b_buffer_finished = true;
    }
}
