use crate::audio_fft::{EWindowType, FWindow};
use crate::circular_audio_buffer::TCircularAudioBuffer;
use crate::dsp;
use crate::fft_algorithm::IFFTAlgorithm;
use crate::modified_real_fft::FModifiedRealFFT;

#[derive(Clone, Default)]
struct FChannelState {
    fft_buffer: Vec<f32>,
    spectrum: Vec<f32>,
    synthesis_frame: Vec<f32>,
    output_accumulator: Vec<f32>,
}

/// Reusable STFT analysis and overlap-add synthesis processor.
pub struct FSTFTProcessor {
    mod_fft: FModifiedRealFFT,
    analysis_window: Option<FWindow>,
    window_size: i32,
    fft_size: i32,
    hop_size: i32,
    num_channels: i32,
    num_bins: i32,
    channels: Vec<FChannelState>,
    peek_buffer: Vec<f32>,
    pending_input_advance_frames: i32,
    frame_window_starts: Vec<i64>,
    next_frame_window_start: i64,
    num_frames_synthesized: i64,
    input_buffer: TCircularAudioBuffer<f32>,
    output_buffer: TCircularAudioBuffer<f32>,
    b_initialized: bool,
    b_frame_analyzed: bool,
    synthesis_normalization: Vec<f32>,
}

impl Default for FSTFTProcessor {
    /// Create an uninitialized STFT processor.
    fn default() -> Self {
        Self {
            mod_fft: FModifiedRealFFT::new(),
            analysis_window: None,
            window_size: 0,
            fft_size: 0,
            hop_size: 0,
            num_channels: 0,
            num_bins: 0,
            channels: Vec::new(),
            peek_buffer: Vec::new(),
            pending_input_advance_frames: 0,
            frame_window_starts: Vec::new(),
            next_frame_window_start: 0,
            num_frames_synthesized: 0,
            input_buffer: TCircularAudioBuffer::new(0),
            output_buffer: TCircularAudioBuffer::new(0),
            b_initialized: false,
            b_frame_analyzed: false,
            synthesis_normalization: Vec::new(),
        }
    }
}

impl FSTFTProcessor {
    /// Create an uninitialized STFT processor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the processor with an injected modified-real-FFT backend.
    pub fn initialize_with_fft(
        &mut self,
        in_window_size: i32,
        in_fft_size: i32,
        in_hop_size: i32,
        in_num_channels: i32,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> bool {
        self.b_initialized = false;
        if in_window_size < 4 || !(in_window_size as u32).is_power_of_two() {
            return false;
        }
        if in_fft_size < in_window_size || !(in_fft_size as u32).is_power_of_two() {
            return false;
        }
        if in_hop_size <= 0 || in_hop_size > in_window_size / 2 {
            return false;
        }
        if in_num_channels <= 0 {
            return false;
        }
        self.window_size = in_window_size;
        self.fft_size = in_fft_size;
        self.hop_size = in_hop_size;
        self.num_channels = in_num_channels;
        self.num_bins = in_fft_size / 2;
        let fft_ready = match fft_algorithm {
            Some(fft) => self.mod_fft.initialize_with_fft(in_fft_size, Some(fft)),
            None => self.mod_fft.initialize(in_fft_size),
        };
        if !fft_ready {
            return false;
        }
        self.analysis_window = Some(FWindow::new(
            EWindowType::Hann,
            in_window_size as usize,
            1,
            false,
        ));
        let mut window_coeff = vec![1.0f32; in_window_size as usize];
        if let Some(window) = self.analysis_window.as_mut() {
            window.apply_to_buffer(&mut window_coeff);
        }
        self.synthesis_normalization
            .resize(in_hop_size as usize, 0.0);
        for (index, normalization) in self.synthesis_normalization.iter_mut().enumerate() {
            let mut overlap_sum = 0.0f32;
            let mut position = index;
            while position < in_window_size as usize {
                overlap_sum += window_coeff[position] * window_coeff[position];
                position += in_hop_size as usize;
            }
            *normalization = if overlap_sum > dsp::SMALL_NUMBER {
                1.0 / overlap_sum
            } else {
                0.0
            };
        }
        self.channels = vec![FChannelState::default(); in_num_channels as usize];
        for channel in &mut self.channels {
            channel.fft_buffer = vec![0.0; in_fft_size as usize];
            channel.spectrum = vec![0.0; in_fft_size as usize];
            channel.synthesis_frame = vec![0.0; in_fft_size as usize];
            channel.output_accumulator = vec![0.0; in_window_size as usize];
        }
        let buffer_capacity = in_window_size * in_num_channels * 4;
        self.input_buffer = TCircularAudioBuffer::new(buffer_capacity as u32);
        self.output_buffer = TCircularAudioBuffer::new(buffer_capacity as u32);
        self.peek_buffer = vec![0.0; (in_window_size * in_num_channels) as usize];
        let frame_window_capacity =
            ((buffer_capacity / in_num_channels + in_window_size) / in_hop_size + 2) as usize;
        self.frame_window_starts = vec![0i64; frame_window_capacity];
        self.b_initialized = true;
        self.reset();
        true
    }

    /// Initialize the processor with the default FFT factory path.
    pub fn initialize(
        &mut self,
        in_window_size: i32,
        in_fft_size: i32,
        in_hop_size: i32,
        in_num_channels: i32,
    ) -> bool {
        self.initialize_with_fft(
            in_window_size,
            in_fft_size,
            in_hop_size,
            in_num_channels,
            None,
        )
    }

    /// Reset buffers, accumulators and analysis state.
    pub fn reset(&mut self) {
        if !self.b_initialized {
            return;
        }
        self.input_buffer.empty();
        self.output_buffer.empty();
        self.pending_input_advance_frames = 0;
        for channel in &mut self.channels {
            channel.output_accumulator.fill(0.0);
        }
        self.input_buffer
            .push_zeros(((self.window_size - self.hop_size) * self.num_channels) as u32);
        self.output_buffer
            .push_zeros((self.hop_size * self.num_channels) as u32);
        self.next_frame_window_start = -(self.window_size - self.hop_size) as i64;
        self.num_frames_synthesized = 0;
        self.b_frame_analyzed = false;
    }

    /// Push interleaved input frames and return the number accepted.
    pub fn push_audio(&mut self, in_interleaved_audio: &[f32]) -> i32 {
        if !self.b_initialized {
            return 0;
        }
        assert!(
            in_interleaved_audio
                .len()
                .is_multiple_of(self.num_channels as usize),
            "STFT input must contain whole frames"
        );
        let num_frames = in_interleaved_audio.len() as i32 / self.num_channels;
        let skipped_frames = num_frames.min(self.pending_input_advance_frames);
        self.pending_input_advance_frames -= skipped_frames;
        let remaining =
            &in_interleaved_audio[skipped_frames as usize * self.num_channels as usize..];
        let frames_to_push = (remaining.len() as i32 / self.num_channels)
            .min((self.input_buffer.remainder() / self.num_channels as u32) as i32);
        skipped_frames
            + (self
                .input_buffer
                .push_slice(&remaining[..frames_to_push as usize * self.num_channels as usize])
                / self.num_channels as usize) as i32
    }

    /// Return whether input and output capacity allow another STFT frame.
    pub fn has_next_frame(&self) -> bool {
        self.b_initialized
            && self.pending_input_advance_frames == 0
            && self.input_buffer.num() as i32 >= self.window_size * self.num_channels
            && self.output_buffer.remainder() as i32 >= self.hop_size * self.num_channels
    }

    /// Return the additional input frames needed to analyze the next frame.
    pub fn get_input_frames_needed_for_next_frame(&self, in_additional_advance_frames: i64) -> i32 {
        if !self.b_initialized {
            return 0;
        }
        assert!(in_additional_advance_frames >= 0);
        let needed = self.window_size as i64
            + in_additional_advance_frames
            + self.pending_input_advance_frames as i64
            - self.input_buffer.num() as i64 / self.num_channels as i64;
        needed.clamp(0, i32::MAX as i64) as i32
    }

    /// Analyze a framed window and fill the per-channel complex spectra.
    fn analyze_frame(&mut self) {
        if self.b_frame_analyzed || !self.has_next_frame() {
            return;
        }
        let interleaved_samples = (self.window_size * self.num_channels) as usize;
        self.input_buffer
            .peek_slice(&mut self.peek_buffer[..interleaved_samples]);
        for channel_index in 0..self.num_channels as usize {
            let mut fft_buffer = std::mem::take(&mut self.channels[channel_index].fft_buffer);
            for frame in 0..self.window_size as usize {
                fft_buffer[frame] =
                    self.peek_buffer[frame * self.num_channels as usize + channel_index];
            }
            if let Some(window) = self.analysis_window.as_mut() {
                window.apply_to_buffer(&mut fft_buffer);
            }
            if self.fft_size > self.window_size {
                fft_buffer[self.window_size as usize..].fill(0.0);
            }
            let mut spectrum = std::mem::take(&mut self.channels[channel_index].spectrum);
            self.mod_fft
                .forward_real_to_complex(&fft_buffer, &mut spectrum);
            self.channels[channel_index].fft_buffer = fft_buffer;
            self.channels[channel_index].spectrum = spectrum;
        }
        self.b_frame_analyzed = true;
    }

    /// Return the mutable complex spectrum for one channel.
    pub fn get_spectrum(&mut self, channel_index: i32) -> &mut [f32] {
        assert!(
            channel_index >= 0 && channel_index < self.num_channels,
            "Channel index is out of range"
        );
        self.analyze_frame();
        let spectrum_len = (self.num_bins * 2) as usize;
        &mut self.channels[channel_index as usize].spectrum[..spectrum_len]
    }

    /// Inverse-transform the spectra, overlap-add and advance the input.
    pub fn synthesize_frame(&mut self, in_input_advance_frames: i32) {
        assert!(self.b_frame_analyzed, "No analyzed frame to synthesize");
        assert!(
            self.output_buffer.remainder() as i32 >= self.hop_size * self.num_channels,
            "STFT output buffer is full"
        );
        for channel_index in 0..self.num_channels as usize {
            let mut synthesis_frame =
                std::mem::take(&mut self.channels[channel_index].synthesis_frame);
            self.mod_fft.inverse_complex_to_real(
                &self.channels[channel_index].spectrum,
                &mut synthesis_frame,
            );
            if let Some(window) = self.analysis_window.as_mut() {
                window.apply_to_buffer(&mut synthesis_frame);
            }
            for index in 0..self.window_size as usize {
                self.channels[channel_index].output_accumulator[index] += synthesis_frame[index];
            }
            self.channels[channel_index].synthesis_frame = synthesis_frame;
        }
        for frame in 0..self.hop_size as usize {
            let normalization = self.synthesis_normalization[frame];
            for channel_index in 0..self.num_channels as usize {
                let sample = self.channels[channel_index].output_accumulator[frame] * normalization;
                self.output_buffer.push(sample);
            }
        }
        let remaining_floats = (self.window_size - self.hop_size) as usize;
        for channel in &mut self.channels {
            channel
                .output_accumulator
                .copy_within(self.hop_size as usize..self.window_size as usize, 0);
            channel.output_accumulator[remaining_floats..].fill(0.0);
        }
        let advance_frames = if in_input_advance_frames >= 0 {
            in_input_advance_frames
        } else {
            self.hop_size
        };
        let advanced_frames =
            self.input_buffer
                .pop_count((advance_frames * self.num_channels) as u32) as i32
                / self.num_channels;
        self.pending_input_advance_frames = advance_frames - advanced_frames;
        let starts_len = self.frame_window_starts.len() as i64;
        self.frame_window_starts[(self.num_frames_synthesized % starts_len) as usize] =
            self.next_frame_window_start;
        self.next_frame_window_start += advance_frames as i64;
        self.num_frames_synthesized += 1;
        self.b_frame_analyzed = false;
    }

    /// Pop interleaved output frames into the destination buffer.
    pub fn pop_output(&mut self, out_interleaved_audio: &mut [f32], in_max_frames: i32) -> i32 {
        let available_frames = self.get_num_output_frames_available();
        let frames_to_pop = in_max_frames.min(available_frames);
        let samples_to_pop = (frames_to_pop * self.num_channels).max(0) as usize;
        if samples_to_pop > 0 {
            assert!(
                out_interleaved_audio.len() >= samples_to_pop,
                "STFT output destination is too short"
            );
            self.output_buffer
                .pop_slice(&mut out_interleaved_audio[..samples_to_pop]);
        }
        frames_to_pop
    }

    /// Return the number of interleaved output frames available.
    pub fn get_num_output_frames_available(&self) -> i32 {
        if self.num_channels == 0 {
            return 0;
        }
        (self.output_buffer.num() / self.num_channels as u32) as i32
    }

    /// Return the analysis-window start frame for a historical or pending frame.
    fn get_frame_window_start(&self, frame_index: i64) -> i64 {
        if frame_index < 0 {
            return -(self.window_size - self.hop_size) as i64 + frame_index * self.hop_size as i64;
        }
        if frame_index == self.num_frames_synthesized {
            return self.next_frame_window_start;
        }
        let starts_len = self.frame_window_starts.len() as i64;
        self.frame_window_starts[(frame_index % starts_len) as usize]
    }

    /// Return the interpolated source position of the next output frame.
    pub fn get_output_source_position(&self) -> f64 {
        if !self.b_initialized {
            return 0.0;
        }
        let next_output_frame = (self.num_frames_synthesized + 1) * self.hop_size as i64
            - self.get_num_output_frames_available() as i64;
        let frame_position =
            (next_output_frame - self.hop_size as i64 - self.window_size as i64 / 2) as f64
                / self.hop_size as f64;
        let frame = frame_position.floor() as i64;
        let alpha = frame_position - frame as f64;
        let window_start = self.get_frame_window_start(frame) as f64
            + (self.get_frame_window_start(frame + 1) as f64
                - self.get_frame_window_start(frame) as f64)
                * alpha;
        window_start + self.window_size as f64 / 2.0
    }

    /// Return the analysis window size.
    pub fn get_window_size(&self) -> i32 {
        self.window_size
    }

    /// Return the configured FFT size.
    pub fn get_fft_size(&self) -> i32 {
        self.fft_size
    }

    /// Return the synthesis hop size.
    pub fn get_hop_size(&self) -> i32 {
        self.hop_size
    }

    /// Return the number of complex bins.
    pub fn get_num_bins(&self) -> i32 {
        self.num_bins
    }

    /// Return the number of interleaved channels.
    pub fn get_num_channels(&self) -> i32 {
        self.num_channels
    }

    /// Return the processing latency in frames.
    pub fn get_latency_frames(&self) -> i32 {
        self.window_size
    }
}
