use crate::filter::{EBiquadFilter, FBiquadFilter};

/// Cascaded parametric equalizer.
pub struct FEqualizer {
    num_channels: usize,
    filter_bands: Vec<FBiquadFilter>,
}

impl Default for FEqualizer {
    /// Create an equalizer with no bands and no channels.
    fn default() -> Self {
        Self {
            num_channels: 0,
            filter_bands: Vec::new(),
        }
    }
}

impl FEqualizer {
    /// Create an equalizer with no bands.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the equalizer bands for a sample rate and channel count.
    pub fn init(&mut self, sample_rate: f32, num_bands: i32, num_channels: i32) {
        self.num_channels = num_channels.max(0) as usize;
        self.filter_bands.clear();
        self.filter_bands
            .resize_with(num_bands.max(0) as usize, FBiquadFilter::new);
        for filter in &mut self.filter_bands {
            filter.init(
                sample_rate,
                self.num_channels,
                EBiquadFilter::ParametricEQ,
                500.0,
                1.0,
                0.0,
            );
        }
    }

    /// Enable or disable one equalizer band.
    pub fn set_band_enabled(&mut self, band: usize, enabled: bool) {
        if let Some(filter) = self.filter_bands.get_mut(band) {
            filter.set_enabled(enabled);
        }
    }

    /// Set all parameters of one equalizer band.
    pub fn set_band_params(&mut self, band: usize, frequency: f32, bandwidth: f32, gain_db: f32) {
        if let Some(filter) = self.filter_bands.get_mut(band) {
            filter.set_params(EBiquadFilter::ParametricEQ, frequency, bandwidth, gain_db);
        }
    }

    /// Set one equalizer band frequency.
    pub fn set_band_frequency(&mut self, band: usize, frequency: f32) {
        if let Some(filter) = self.filter_bands.get_mut(band) {
            filter.set_frequency(frequency);
        }
    }

    /// Set one equalizer band bandwidth.
    pub fn set_band_bandwidth(&mut self, band: usize, bandwidth: f32) {
        if let Some(filter) = self.filter_bands.get_mut(band) {
            filter.set_bandwidth(bandwidth);
        }
    }

    /// Set one equalizer band gain in decibels.
    pub fn set_band_gain_db(&mut self, band: usize, gain_db: f32) {
        if let Some(filter) = self.filter_bands.get_mut(band) {
            filter.set_gain_db(gain_db);
        }
    }

    /// Process one interleaved frame through all enabled bands.
    pub fn process_audio_frame(&mut self, in_audio: &[f32], out_audio: &mut [f32]) {
        if self.num_channels == 0 || out_audio.len() < self.num_channels {
            return;
        }
        let count = in_audio.len().min(self.num_channels);
        out_audio[..count].copy_from_slice(&in_audio[..count]);
        for filter in &mut self.filter_bands {
            filter.process_audio_frame_in_place(&mut out_audio[..self.num_channels]);
        }
    }

    /// Process an interleaved audio buffer frame by frame.
    pub fn process_audio_buffer(&mut self, in_audio: &[f32], out_audio: &mut [f32]) {
        if self.num_channels == 0 {
            return;
        }
        for frame in 0..in_audio.len() / self.num_channels {
            let start = frame * self.num_channels;
            let end = (start + self.num_channels).min(in_audio.len());
            let out_end = (start + self.num_channels).min(out_audio.len());
            if out_end < end {
                break;
            }
            self.process_audio_frame(&in_audio[start..end], &mut out_audio[start..out_end]);
        }
    }
}
