use std::f32::consts::TAU;
use std::sync::Arc;

use parking_lot::RwLock;

use crate::niagara_data_channel::ETickingGroup;

/// Supported audio-buffer consumer targets (`EAudioBufferUsage`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EAudioBufferUsage {
    #[default]
    Unused,
    CpuOnly,
    GpuOnly,
    Both,
}

/// Supported spectrum-buffer consumer targets (`ESpectrumBufferUsage`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ESpectrumBufferUsage {
    #[default]
    Unused,
    CpuOnly,
    GpuOnly,
    Both,
}

/// Shared audio/spectrum consumer usage descriptor (`FNDIAudio_SharedResourceUsage`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FNDIAudioSharedResourceUsage {
    pub audio_usage: EAudioBufferUsage,
    pub spectrum_usage: ESpectrumBufferUsage,
}

impl FNDIAudioSharedResourceUsage {
    /// Return true when CPU access is required for audio samples.
    pub fn uses_audio_cpu(self) -> bool {
        matches!(
            self.audio_usage,
            EAudioBufferUsage::CpuOnly | EAudioBufferUsage::Both
        )
    }

    /// Return true when GPU access is required for audio samples.
    pub fn uses_audio_gpu(self) -> bool {
        matches!(
            self.audio_usage,
            EAudioBufferUsage::GpuOnly | EAudioBufferUsage::Both
        )
    }

    /// Return true when CPU access is required for spectrum samples.
    pub fn uses_spectrum_cpu(self) -> bool {
        matches!(
            self.spectrum_usage,
            ESpectrumBufferUsage::CpuOnly | ESpectrumBufferUsage::Both
        )
    }

    /// Return true when GPU access is required for spectrum samples.
    pub fn uses_spectrum_gpu(self) -> bool {
        matches!(
            self.spectrum_usage,
            ESpectrumBufferUsage::GpuOnly | ESpectrumBufferUsage::Both
        )
    }

    /// Combine CPU/GPU boolean flags into `EAudioBufferUsage`.
    pub fn audio_usage_from_flags(b_cpu: bool, b_gpu: bool) -> EAudioBufferUsage {
        match (b_cpu, b_gpu) {
            (true, true) => EAudioBufferUsage::Both,
            (true, false) => EAudioBufferUsage::CpuOnly,
            (false, true) => EAudioBufferUsage::GpuOnly,
            (false, false) => EAudioBufferUsage::Unused,
        }
    }
}

/// Window length specification for audio sampling (`ESamplingWindowMethod`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ESamplingWindowMethod {
    ByTime,
    #[default]
    ByCount,
}

/// Resource lookup key matching UE `FNDIAudio_SharedResource::FResourceKey`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNDIAudioResourceKey {
    pub submix_id: u64,
    pub audio_resampling_resolution: i32,
    pub spectrum_sampling_resolution: i32,
    pub max_channel_count: i32,
    pub minimum_frequency: f32,
    pub maximum_frequency: f32,
    pub noise_floor_db: f32,
    pub device_id: u32,
    pub b_use_latest_audio: bool,
    pub b_resample_audio: bool,
    pub b_generate_spectrum: bool,
    pub b_continuous_sampling: bool,
    pub sampling_method: ESamplingWindowMethod,
    pub sampling_window_count: i32,
    pub sampling_window_ms: f32,
}

impl Default for FNDIAudioResourceKey {
    /// Construct a default audio sampling resource key.
    fn default() -> Self {
        Self {
            submix_id: 0,
            audio_resampling_resolution: 256,
            spectrum_sampling_resolution: 32,
            max_channel_count: 0,
            minimum_frequency: 20.0,
            maximum_frequency: 20_000.0,
            noise_floor_db: -60.0,
            device_id: 0,
            b_use_latest_audio: false,
            b_resample_audio: false,
            b_generate_spectrum: true,
            b_continuous_sampling: true,
            sampling_method: ESamplingWindowMethod::ByCount,
            sampling_window_count: 1024,
            sampling_window_ms: 20.0,
        }
    }
}

impl FNDIAudioResourceKey {
    /// Return true when an existing resource with `self` can serve requests for `other`.
    pub fn can_support(&self, other: &Self) -> bool {
        self.submix_id == other.submix_id
            && self.device_id == other.device_id
            && self.audio_resampling_resolution == other.audio_resampling_resolution
            && self.spectrum_sampling_resolution == other.spectrum_sampling_resolution
            && (self.max_channel_count == 0
                || (other.max_channel_count > 0
                    && self.max_channel_count >= other.max_channel_count))
            && (self.minimum_frequency - other.minimum_frequency).abs() < 1e-3
            && (self.maximum_frequency - other.maximum_frequency).abs() < 1e-3
            && (self.noise_floor_db - other.noise_floor_db).abs() < 1e-3
            && self.b_use_latest_audio == other.b_use_latest_audio
            && self.b_resample_audio == other.b_resample_audio
            && self.b_generate_spectrum == other.b_generate_spectrum
            && self.b_continuous_sampling == other.b_continuous_sampling
            && self.sampling_method == other.sampling_method
            && self.sampling_window_count == other.sampling_window_count
            && (self.sampling_window_ms - other.sampling_window_ms).abs() < 1e-3
    }
}

/// Clamp spectrum frequency and band count to UE Niagara supported ranges.
pub fn clamp_spectrum_settings(min_freq: &mut f32, max_freq: &mut f32, num_bands: &mut i32) {
    *min_freq = min_freq.max(20.0);
    *max_freq = max_freq.min(20_000.0).max(*min_freq);
    *num_bands = (*num_bands).clamp(1, 16_384);
}

/// Compute logarithmic octave span between `min_freq` and `max_freq`.
pub fn get_num_octaves(min_freq: f32, max_freq: f32) -> f32 {
    let lo = min_freq.max(20.0);
    let hi = max_freq.max(lo);
    (hi.log2() - lo.log2()).max(0.01)
}

/// Compute constant-Q bands per octave for `num_bands` over `num_octaves`.
pub fn get_num_bands_per_octave(num_bands: i32, num_octaves: f32) -> f32 {
    let oct = num_octaves.max(0.01);
    (num_bands as f32 / oct).max(0.01)
}

/// Choose the log2 FFT size matching UE `GetFFTSettings` (`[8, 13]`).
pub fn compute_log2_fft_size(min_freq: f32, sample_rate: f32, num_bands_per_octave: f32) -> i32 {
    const MIN_LOG2: i32 = 8;
    const MAX_LOG2: i32 = 13;
    let bpo = num_bands_per_octave.max(0.01);
    let min_spacing = ((2.0f32.powf(1.0 / bpo) - 1.0) * min_freq).max(0.01);
    let desired_fft_size = (3.0 * sample_rate / min_spacing).ceil() as i32;
    let mut log2_size = MIN_LOG2;
    while desired_fft_size > (1 << log2_size) && log2_size < MAX_LOG2 {
        log2_size += 1;
    }
    log2_size
}

/// Compute CQT bandwidth stretch factor clamped to `[0.5, 2.0]`.
pub fn get_bandwidth_stretch(
    sample_rate: f32,
    fft_size: f32,
    num_bands_per_octave: f32,
    min_freq: f32,
) -> f32 {
    let min_spacing =
        ((2.0f32.powf(1.0 / num_bands_per_octave.max(0.01)) - 1.0) * min_freq).max(0.01);
    let bin_spacing = sample_rate / fft_size.max(1.0);
    (bin_spacing / min_spacing).clamp(0.5, 2.0)
}

/// Generate a periodic Blackman analysis window matching `Audio::GenerateBlackmanWindow`.
pub fn generate_blackman_window(len: usize) -> Vec<f32> {
    if len == 0 {
        return Vec::new();
    }
    let denom = len as f32;
    (0..len)
        .map(|i| {
            let phase = TAU * (i as f32) / denom;
            0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos()
        })
        .collect()
}

/// Shared submix audio & spectrum sampler (`FNDIAudio_SharedResource`).
#[derive(Debug)]
pub struct FNDIAudioSharedResource {
    pub key: FNDIAudioResourceKey,
    pub sample_rate: f32,
    pub active_channel_count: i32,
    pending_interleaved: Vec<f32>,
    resampled_audio_buffer: Vec<f32>,
    planar_spectrum_buffer: Vec<f32>,
    audio_cpu_refs: i32,
    audio_gpu_refs: i32,
    spectrum_cpu_refs: i32,
    spectrum_gpu_refs: i32,
}

impl FNDIAudioSharedResource {
    /// Create a shared audio sampling resource from a resource key.
    pub fn new(key: FNDIAudioResourceKey) -> Self {
        Self {
            key,
            sample_rate: 0.0,
            active_channel_count: 0,
            pending_interleaved: Vec::new(),
            resampled_audio_buffer: Vec::new(),
            planar_spectrum_buffer: Vec::new(),
            audio_cpu_refs: 0,
            audio_gpu_refs: 0,
            spectrum_cpu_refs: 0,
            spectrum_gpu_refs: 0,
        }
    }

    /// Increment consumer reference counts according to `usage`.
    pub fn register_user(&mut self, usage: FNDIAudioSharedResourceUsage) {
        if usage.uses_audio_cpu() {
            self.audio_cpu_refs += 1;
        }
        if usage.uses_audio_gpu() {
            self.audio_gpu_refs += 1;
        }
        if usage.uses_spectrum_cpu() {
            self.spectrum_cpu_refs += 1;
        }
        if usage.uses_spectrum_gpu() {
            self.spectrum_gpu_refs += 1;
        }
    }

    /// Decrement consumer reference counts according to `usage`.
    pub fn unregister_user(&mut self, usage: FNDIAudioSharedResourceUsage) {
        if usage.uses_audio_cpu() {
            self.audio_cpu_refs = (self.audio_cpu_refs - 1).max(0);
        }
        if usage.uses_audio_gpu() {
            self.audio_gpu_refs = (self.audio_gpu_refs - 1).max(0);
        }
        if usage.uses_spectrum_cpu() {
            self.spectrum_cpu_refs = (self.spectrum_cpu_refs - 1).max(0);
        }
        if usage.uses_spectrum_gpu() {
            self.spectrum_gpu_refs = (self.spectrum_gpu_refs - 1).max(0);
        }
    }

    /// Return true when at least one CPU or GPU consumer holds a reference.
    pub fn is_used(&self) -> bool {
        self.audio_cpu_refs > 0
            || self.audio_gpu_refs > 0
            || self.spectrum_cpu_refs > 0
            || self.spectrum_gpu_refs > 0
    }

    /// Ingest an interleaved submix buffer, stripping extra channels when `max_channel_count > 0`.
    pub fn push_submix_buffer(&mut self, audio_data: &[f32], num_channels: i32, sample_rate: i32) {
        if num_channels <= 0 || sample_rate <= 0 {
            return;
        }
        self.sample_rate = sample_rate as f32;
        let max_ch = self.key.max_channel_count;
        if max_ch > 0 && max_ch < num_channels {
            let frames = audio_data.len() / (num_channels as usize);
            self.pending_interleaved.reserve(frames * max_ch as usize);
            for frame in 0..frames {
                let base = frame * num_channels as usize;
                self.pending_interleaved
                    .extend_from_slice(&audio_data[base..base + max_ch as usize]);
            }
            self.active_channel_count = max_ch;
        } else {
            self.pending_interleaved.extend_from_slice(audio_data);
            self.active_channel_count = num_channels;
        }
    }

    /// Process buffered submix audio into resampled waveform and normalized CQT spectrum bands.
    pub fn collect_audio(&mut self) {
        let ch = self.active_channel_count.max(0) as usize;
        if ch == 0 || self.sample_rate <= 0.0 || self.pending_interleaved.is_empty() {
            return;
        }
        let frames = self.pending_interleaved.len() / ch;
        if frames == 0 {
            return;
        }

        if self.key.b_resample_audio && self.key.audio_resampling_resolution > 0 {
            let res = self.key.audio_resampling_resolution as usize;
            self.resampled_audio_buffer.resize(res * ch, 0.0);
            for c in 0..ch {
                for dst_i in 0..res {
                    let src_pos = if res > 1 {
                        (dst_i as f32) * ((frames - 1) as f32) / ((res - 1) as f32)
                    } else {
                        0.0
                    };
                    let i0 = (src_pos.floor() as usize).min(frames - 1);
                    let i1 = (i0 + 1).min(frames - 1);
                    let frac = src_pos - i0 as f32;
                    let s0 = self.pending_interleaved[i0 * ch + c];
                    let s1 = self.pending_interleaved[i1 * ch + c];
                    self.resampled_audio_buffer[c * res + dst_i] = s0 + (s1 - s0) * frac;
                }
            }
        }

        if self.key.b_generate_spectrum && self.key.spectrum_sampling_resolution > 0 {
            self.build_spectrum(ch, frames);
        }
        self.pending_interleaved.clear();
    }

    /// Compute Blackman-windowed logarithmic band power spectrum normalized to `[0, 1]`.
    fn build_spectrum(&mut self, channels: usize, frames: usize) {
        let mut min_f = self.key.minimum_frequency;
        let mut max_f = self.key.maximum_frequency;
        let mut num_bands = self.key.spectrum_sampling_resolution;
        clamp_spectrum_settings(&mut min_f, &mut max_f, &mut num_bands);
        let bands = num_bands as usize;

        self.planar_spectrum_buffer.clear();
        self.planar_spectrum_buffer.resize(bands * channels, 0.0);

        let win_len = frames.min(1024);
        let window = generate_blackman_window(win_len);
        let octaves = get_num_octaves(min_f, max_f);
        let bpo = get_num_bands_per_octave(num_bands, octaves);
        let noise_floor = self.key.noise_floor_db;
        let db_scale = 1.0 / (-noise_floor).max(1.0);
        let inv_n2 = 1.0 / ((win_len * win_len) as f32);

        for c in 0..channels {
            let mut windowed = vec![0.0f32; win_len];
            for (i, w) in window.iter().enumerate() {
                windowed[i] = self.pending_interleaved[i * channels + c] * w;
            }
            for b in 0..bands {
                let center_freq = min_f * 2.0f32.powf((b as f32) / bpo);
                let omega = TAU * center_freq / self.sample_rate;
                let mut re = 0.0f32;
                let mut im = 0.0f32;
                for (n, &sample) in windowed.iter().enumerate() {
                    let angle = omega * (n as f32);
                    re += sample * angle.cos();
                    im -= sample * angle.sin();
                }
                let power = (re * re + im * im) * inv_n2;
                let db = if power > 1e-12 {
                    (10.0 * power.log10()).max(noise_floor)
                } else {
                    noise_floor
                };
                self.planar_spectrum_buffer[c * bands + b] =
                    ((db - noise_floor) * db_scale).clamp(0.0, 1.0);
            }
        }
    }

    /// Return the planar resampled waveform buffer `(channel_count, frame_count, samples)`.
    pub fn read_audio_buffer(&self) -> (i32, i32, &[f32]) {
        (
            self.active_channel_count,
            self.key.audio_resampling_resolution,
            &self.resampled_audio_buffer,
        )
    }

    /// Return the planar normalized spectrum buffer `(channel_count, band_count, bands)`.
    pub fn read_spectrum_buffer(&self) -> (i32, i32, &[f32]) {
        (
            self.active_channel_count,
            self.key.spectrum_sampling_resolution,
            &self.planar_spectrum_buffer,
        )
    }
}

/// Per-world shared audio-sampling registry matching UE `FNDIAudio_GeneratedData`.
#[derive(Default)]
pub struct FNDIAudioGeneratedData {
    resources: RwLock<Vec<Arc<RwLock<FNDIAudioSharedResource>>>>,
}

impl FNDIAudioGeneratedData {
    /// Tick group during which shared audio buffers are collected.
    pub const GENERATED_DATA_TICK_GROUP: ETickingGroup = ETickingGroup::PrePhysics;

    /// Look up an existing compatible shared resource or create and register a new one.
    pub fn get_shared_resource(
        &self,
        usage: FNDIAudioSharedResourceUsage,
        key: FNDIAudioResourceKey,
    ) -> Arc<RwLock<FNDIAudioSharedResource>> {
        {
            let guard = self.resources.read();
            for existing in guard.iter() {
                if existing.read().key.can_support(&key) {
                    existing.write().register_user(usage);
                    return Arc::clone(existing);
                }
            }
        }
        let mut res = FNDIAudioSharedResource::new(key);
        res.register_user(usage);
        let shared = Arc::new(RwLock::new(res));
        self.resources.write().push(Arc::clone(&shared));
        shared
    }

    /// Collect pending audio on all active resources and prune unused entries.
    pub fn tick(&self, tick_group: ETickingGroup) {
        if tick_group != Self::GENERATED_DATA_TICK_GROUP {
            return;
        }
        let mut guard = self.resources.write();
        guard.retain(|res| res.read().is_used());
        for res in guard.iter() {
            res.write().collect_audio();
        }
    }

    /// Return the number of currently tracked shared audio resources.
    pub fn resource_count(&self) -> usize {
        self.resources.read().len()
    }
}
