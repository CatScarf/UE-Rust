use crate::dsp;
use crate::filter::EBiquadFilter;
use crate::variable_pole_filter::{EFilterOrder, FVariablePoleFilter};

/// Variable-pole filters owned by one Linkwitz-Riley band.
#[derive(Default)]
pub struct FLinkwitzRileyBandFilter {
    pub filters: Vec<FVariablePoleFilter>,
}

/// Crossover frequency and its computed bandwidth.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FCrossoverBandwidthPair {
    pub frequency: f32,
    pub bandwidth: f32,
}

/// Contiguous storage for a multi-band audio buffer.
#[derive(Clone, Debug, Default)]
pub struct FMultibandBuffer {
    pub buffer: Vec<f32>,
    pub num_bands: usize,
    pub num_samples: usize,
}

impl FMultibandBuffer {
    /// Create a zero-filled buffer for the requested bands and samples.
    pub fn new(in_bands: usize, in_samples: usize) -> Self {
        Self {
            buffer: vec![0.0; in_bands * in_samples],
            num_bands: in_bands,
            num_samples: in_samples,
        }
    }

    /// Reinitialize the buffer dimensions and zero all samples.
    pub fn init(&mut self, in_bands: usize, in_samples: usize) {
        self.num_bands = in_bands;
        self.num_samples = in_samples;
        self.buffer.resize(in_bands * in_samples, 0.0);
        self.buffer.fill(0.0);
    }

    /// Change the band count and zero the buffer.
    pub fn set_bands(&mut self, in_bands: usize) {
        self.num_bands = in_bands;
        self.reset();
    }

    /// Change the samples-per-band count and zero the buffer.
    pub fn set_samples(&mut self, in_samples: usize) {
        self.num_samples = in_samples;
        self.reset();
    }

    /// Zero all band storage.
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.buffer.resize(self.num_samples * self.num_bands, 0.0);
    }

    /// Return one band slice or an empty slice when out of range.
    pub fn band(&self, band_index: usize) -> &[f32] {
        if band_index >= self.num_bands {
            return &[];
        }
        let start = band_index * self.num_samples;
        let end = start + self.num_samples;
        self.buffer.get(start..end).unwrap_or(&[])
    }

    /// Return one mutable band slice or an empty slice when out of range.
    pub fn band_mut(&mut self, band_index: usize) -> &mut [f32] {
        if band_index >= self.num_bands {
            return &mut [];
        }
        let start = band_index * self.num_samples;
        let end = start + self.num_samples;
        self.buffer.get_mut(start..end).unwrap_or(&mut [])
    }

    /// Iterate over all band slices.
    pub fn bands(&self) -> impl Iterator<Item = &[f32]> {
        self.buffer
            .chunks(self.num_samples.max(1))
            .take(self.num_bands)
    }

    /// Iterate over all mutable band slices.
    pub fn bands_mut(&mut self) -> impl Iterator<Item = &mut [f32]> {
        let samples = self.num_samples.max(1);
        self.buffer.chunks_mut(samples).take(self.num_bands)
    }
}

/// Multi-band Linkwitz-Riley filter bank with phase compensation.
pub struct FLinkwitzRileyBandSplitter {
    filter_order: EFilterOrder,
    num_bands: usize,
    num_channels: usize,
    sample_rate: f32,
    shared_buffer: Vec<f32>,
    band_work_buffer: Vec<f32>,
    band_scratch: Vec<f32>,
    shared_scratch: Vec<f32>,
    band_filters: Vec<FLinkwitzRileyBandFilter>,
    crossovers: Vec<FCrossoverBandwidthPair>,
}

impl Default for FLinkwitzRileyBandSplitter {
    /// Create a single-band passthrough splitter.
    fn default() -> Self {
        Self {
            filter_order: EFilterOrder::FourPole,
            num_bands: 1,
            num_channels: 2,
            sample_rate: 48000.0,
            shared_buffer: Vec::new(),
            band_work_buffer: Vec::new(),
            band_scratch: Vec::new(),
            shared_scratch: Vec::new(),
            band_filters: Vec::new(),
            crossovers: Vec::new(),
        }
    }
}

impl FLinkwitzRileyBandSplitter {
    /// Create a single-band passthrough splitter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize band filters for the crossover frequencies.
    pub fn init(
        &mut self,
        in_channels: i32,
        in_sample_rate: f32,
        in_filter_order: EFilterOrder,
        in_phase_compensate: bool,
        in_crossovers: &[f32],
    ) {
        self.num_bands = in_crossovers.len() + 1;
        self.num_channels = in_channels.max(0) as usize;
        if self.num_bands <= 1 {
            return;
        }
        self.filter_order = in_filter_order;
        self.sample_rate = in_sample_rate;
        self.band_filters = (0..self.num_bands)
            .map(|_| FLinkwitzRileyBandFilter::default())
            .collect();
        let bandwidth = dsp::get_bandwidth_from_q(Self::get_q(in_filter_order));
        self.crossovers = in_crossovers
            .iter()
            .map(|frequency| FCrossoverBandwidthPair {
                frequency: *frequency,
                bandwidth,
            })
            .collect();
        self.shared_buffer = vec![0.0; self.num_channels];
        self.band_work_buffer = vec![0.0; self.num_channels];
        self.band_scratch = vec![0.0; self.num_channels];
        self.shared_scratch = vec![0.0; self.num_channels];
        let crossovers = self.crossovers.clone();
        let band_zero_filters = self.num_bands - 1;
        self.band_filters[0].filters = (0..band_zero_filters)
            .map(|_| FVariablePoleFilter::new())
            .collect();
        self.band_filters[0].filters[0].init(
            in_filter_order,
            in_sample_rate,
            self.num_channels as i32,
            crossovers[0].frequency,
            EBiquadFilter::ButterworthLowPass,
            crossovers[0].bandwidth,
            0.0,
        );
        for (filter_id, filter) in self.band_filters[0].filters.iter_mut().enumerate().skip(1) {
            let crossover = crossovers[filter_id];
            filter.init(
                in_filter_order,
                in_sample_rate,
                self.num_channels as i32,
                crossover.frequency,
                EBiquadFilter::AllPass,
                crossover.bandwidth,
                0.0,
            );
        }
        let last_band = self.num_bands - 1;
        let last_filter_count = if in_phase_compensate {
            self.num_bands - last_band
        } else {
            (self.num_bands - last_band).clamp(1, 2)
        };
        self.band_filters[last_band].filters = (0..last_filter_count)
            .map(|_| FVariablePoleFilter::new())
            .collect();
        let last_crossover = crossovers[crossovers.len() - 1];
        self.band_filters[last_band].filters[0].init(
            in_filter_order,
            in_sample_rate,
            self.num_channels as i32,
            last_crossover.frequency,
            EBiquadFilter::ButterworthHighPass,
            last_crossover.bandwidth,
            0.0,
        );
        if self.num_bands <= 2 {
            return;
        }
        for band_id in 1..self.num_bands - 1 {
            let num_filters = self.num_bands - band_id;
            let filter_count = if in_phase_compensate {
                num_filters
            } else {
                num_filters.clamp(1, 2)
            };
            self.band_filters[band_id].filters = (0..filter_count)
                .map(|_| FVariablePoleFilter::new())
                .collect();
            let high_pass = crossovers[band_id - 1];
            let low_pass = crossovers[band_id];
            self.band_filters[band_id].filters[0].init(
                in_filter_order,
                in_sample_rate,
                self.num_channels as i32,
                high_pass.frequency,
                EBiquadFilter::ButterworthHighPass,
                high_pass.bandwidth,
                0.0,
            );
            self.band_filters[band_id].filters[1].init(
                in_filter_order,
                in_sample_rate,
                self.num_channels as i32,
                low_pass.frequency,
                EBiquadFilter::ButterworthLowPass,
                low_pass.bandwidth,
                0.0,
            );
            for (filter_id, filter) in self.band_filters[band_id]
                .filters
                .iter_mut()
                .enumerate()
                .skip(2)
            {
                let crossover_id = band_id + filter_id - 1;
                let crossover = crossovers[crossover_id];
                filter.init(
                    in_filter_order,
                    in_sample_rate,
                    self.num_channels as i32,
                    crossover.frequency,
                    EBiquadFilter::AllPass,
                    crossover.bandwidth,
                    0.0,
                );
            }
        }
    }

    /// Process one frame into the first sample of every output band.
    pub fn process_audio_frame(&mut self, in_buffer: &[f32], out_buffer: &mut FMultibandBuffer) {
        let num_channels = self.num_channels;
        if num_channels == 0 || in_buffer.len() < num_channels {
            return;
        }
        if self.num_bands <= 1 {
            let band = out_buffer.band_mut(0);
            if band.len() >= num_channels {
                band[..num_channels].copy_from_slice(&in_buffer[..num_channels]);
            }
            return;
        }
        let Self {
            band_filters,
            shared_buffer,
            band_work_buffer,
            band_scratch,
            shared_scratch,
            num_bands,
            filter_order,
            ..
        } = self;
        shared_buffer[..num_channels].copy_from_slice(&in_buffer[..num_channels]);
        for band_id in 0..*num_bands {
            let Some(band_filter) = band_filters.get_mut(band_id) else {
                continue;
            };
            let mut first_filter_id = 0;
            if band_id > 0
                && let Some(first_filter) = band_filter.filters.first_mut()
            {
                shared_scratch[..num_channels].copy_from_slice(&shared_buffer[..num_channels]);
                first_filter.process_audio_frame(
                    &shared_scratch[..num_channels],
                    &mut shared_buffer[..num_channels],
                );
                first_filter_id = 1;
            }
            band_work_buffer[..num_channels].copy_from_slice(&shared_buffer[..num_channels]);
            for filter in band_filter.filters.iter_mut().skip(first_filter_id) {
                filter.process_audio_frame(
                    &band_work_buffer[..num_channels],
                    &mut band_scratch[..num_channels],
                );
                std::mem::swap(band_work_buffer, band_scratch);
            }
            if ((*filter_order as u32) & 1) == 1 && (band_id & 1) == 1 {
                for sample in &mut band_work_buffer[..num_channels] {
                    *sample = -*sample;
                }
            }
            let out_band = out_buffer.band_mut(band_id);
            if out_band.len() >= num_channels {
                out_band[..num_channels].copy_from_slice(&band_work_buffer[..num_channels]);
            }
        }
    }

    /// Process a contiguous buffer and write all bands for every frame.
    pub fn process_audio_buffer(
        &mut self,
        in_buffer: &[f32],
        out_buffer: &mut FMultibandBuffer,
        num_frames: i32,
    ) {
        let num_channels = self.num_channels;
        if num_channels == 0 || num_frames <= 0 {
            return;
        }
        let num_samples = num_channels * num_frames as usize;
        if self.num_bands <= 1 {
            let band = out_buffer.band_mut(0);
            let copy_count = band.len().min(in_buffer.len()).min(num_samples);
            if copy_count > 0 {
                band[..copy_count].copy_from_slice(&in_buffer[..copy_count]);
            }
            return;
        }
        let mut frame_output = FMultibandBuffer::new(self.num_bands, num_channels);
        for (frame_index, input_frame) in in_buffer
            .chunks_exact(num_channels)
            .take(num_frames as usize)
            .enumerate()
        {
            self.process_audio_frame(input_frame, &mut frame_output);
            let offset = frame_index * num_channels;
            for (out_band, frame_band) in out_buffer.bands_mut().zip(frame_output.bands()) {
                if out_band.len() >= offset + num_channels {
                    out_band[offset..offset + num_channels]
                        .copy_from_slice(&frame_band[..num_channels]);
                }
            }
        }
    }

    /// Update crossover frequencies without rebuilding filter topology.
    pub fn set_crossovers(&mut self, in_crossover_frequencies: &[f32]) {
        if in_crossover_frequencies.len() != self.crossovers.len()
            || self.num_bands <= 1
            || self.band_filters.is_empty()
        {
            return;
        }
        let bandwidth = dsp::get_bandwidth_from_q(Self::get_q(self.filter_order));
        self.crossovers = in_crossover_frequencies
            .iter()
            .map(|frequency| FCrossoverBandwidthPair {
                frequency: *frequency,
                bandwidth,
            })
            .collect();
        let crossovers = self.crossovers.clone();
        if let Some(first_filter) = self.band_filters[0].filters.first_mut() {
            first_filter.set_params(
                EBiquadFilter::ButterworthLowPass,
                crossovers[0].frequency,
                crossovers[0].bandwidth,
                0.0,
            );
        }
        for (filter_id, filter) in self.band_filters[0].filters.iter_mut().enumerate().skip(1) {
            let crossover = crossovers[filter_id];
            filter.set_params(
                EBiquadFilter::AllPass,
                crossover.frequency,
                crossover.bandwidth,
                0.0,
            );
        }
        let last_band = self.num_bands - 1;
        if let Some(first_filter) = self.band_filters[last_band].filters.first_mut() {
            let crossover = crossovers[crossovers.len() - 1];
            first_filter.set_params(
                EBiquadFilter::ButterworthHighPass,
                crossover.frequency,
                crossover.bandwidth,
                0.0,
            );
        }
        if self.num_bands <= 2 {
            return;
        }
        for band_id in 1..self.num_bands - 1 {
            let Some(band_filter) = self.band_filters.get_mut(band_id) else {
                continue;
            };
            if let Some(first_filter) = band_filter.filters.first_mut() {
                let crossover = crossovers[band_id - 1];
                first_filter.set_params(
                    EBiquadFilter::ButterworthHighPass,
                    crossover.frequency,
                    crossover.bandwidth,
                    0.0,
                );
            }
            if let Some(second_filter) = band_filter.filters.get_mut(1) {
                let crossover = crossovers[band_id];
                second_filter.set_params(
                    EBiquadFilter::ButterworthLowPass,
                    crossover.frequency,
                    crossover.bandwidth,
                    0.0,
                );
            }
            for (filter_id, filter) in band_filter.filters.iter_mut().enumerate().skip(2) {
                let crossover_id = band_id + filter_id - 1;
                let crossover = crossovers[crossover_id];
                filter.set_params(
                    EBiquadFilter::AllPass,
                    crossover.frequency,
                    crossover.bandwidth,
                    0.0,
                );
            }
        }
    }

    /// Return the Q scaling needed to place a stacked crossover at -6 dB.
    fn get_q(in_filter_order: EFilterOrder) -> f32 {
        let num_filters = in_filter_order as i32;
        if num_filters <= 0 {
            return 1.0;
        }
        let q_db = (3.0 * num_filters as f32 - 6.0) / num_filters as f32;
        dsp::convert_to_linear(q_db)
    }
}
