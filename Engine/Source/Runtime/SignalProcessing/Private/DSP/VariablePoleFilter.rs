use crate::filter::{EBiquadFilter, FBiquadFilter};

/// Filter order supported by variable-pole filters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum EFilterOrder {
    TwoPole = 1,
    #[default]
    FourPole = 2,
    SixPole = 3,
    EightPole = 4,
}

/// Cascaded biquad filter whose pole count is selected at initialization.
pub struct FVariablePoleFilter {
    pub num_filters: usize,
    pub num_channels: usize,
    pub filter_type: EBiquadFilter,
    filters: Vec<FBiquadFilter>,
}

impl Default for FVariablePoleFilter {
    /// Create an uninitialized low-pass variable-pole filter.
    fn default() -> Self {
        Self {
            num_filters: 0,
            num_channels: 0,
            filter_type: EBiquadFilter::Lowpass,
            filters: Vec::new(),
        }
    }
}

impl FVariablePoleFilter {
    /// Create an uninitialized variable-pole filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the requested number of cascaded biquad filters.
    #[allow(clippy::too_many_arguments)]
    pub fn init(
        &mut self,
        order: EFilterOrder,
        sample_rate: f32,
        num_channels: i32,
        frequency: f32,
        filter_type: EBiquadFilter,
        bandwidth: f32,
        gain: f32,
    ) {
        self.num_filters = order as usize;
        self.num_channels = num_channels.max(0) as usize;
        self.filter_type = filter_type;
        self.filters.clear();
        for _ in 0..self.num_filters {
            let mut filter = FBiquadFilter::new();
            filter.init(
                sample_rate,
                self.num_channels,
                filter_type,
                frequency,
                bandwidth,
                gain,
            );
            self.filters.push(filter);
        }
    }

    /// Update every cascaded biquad filter's parameters.
    pub fn set_params(
        &mut self,
        filter_type: EBiquadFilter,
        cutoff_frequency: f32,
        bandwidth: f32,
        gain: f32,
    ) {
        for filter in &mut self.filters {
            filter.set_params(filter_type, cutoff_frequency, bandwidth, gain);
        }
    }

    /// Process one interleaved frame through the cascaded filter bank.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        if self.num_filters == 0 || in_frame.len() < self.num_channels {
            return;
        }
        if out_frame.len() < self.num_channels {
            return;
        }
        let Some((first, rest)) = self.filters.split_first_mut() else {
            return;
        };
        first.process_audio_frame(in_frame, out_frame);
        for filter in rest {
            filter.process_audio_frame_in_place(&mut out_frame[..self.num_channels]);
        }
    }

    /// Process an interleaved buffer frame by frame.
    pub fn process_audio_buffer(
        &mut self,
        in_frame: &[f32],
        out_frame: &mut [f32],
        num_frames: i32,
    ) {
        if self.num_filters == 0 || self.num_channels == 0 || num_frames <= 0 {
            return;
        }
        for (input, output) in in_frame
            .chunks_exact(self.num_channels)
            .zip(out_frame.chunks_exact_mut(self.num_channels))
            .take(num_frames as usize)
        {
            self.process_audio_frame(input, output);
        }
    }

    /// Reset the state of every cascaded biquad filter.
    pub fn reset(&mut self) {
        for filter in &mut self.filters {
            filter.reset();
        }
    }

    /// Return the cascaded biquad filters.
    pub fn get_filters(&self) -> &[FBiquadFilter] {
        &self.filters
    }
}
