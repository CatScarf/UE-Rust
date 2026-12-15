/// Two-value state for block-IIR filter processing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FBlockIIRState {
    pub s1: f32,
    pub s2: f32,
}

/// Last two input and output samples of a processed buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FBlockIIRHistory {
    pub x1: f32,
    pub x2: f32,
    pub y1: f32,
    pub y2: f32,
}

/// Values that characterize one filter's current design.
pub type FBlockIIRFilterDesign = Vec<f32>;

/// Trait implemented by second-order filters that can use the block IIR path.
pub trait FBlockIIRFilterTraits {
    /// Return the number of channels in the filter.
    fn get_num_channels(&self) -> i32;
    /// Return whether block processing is currently enabled.
    fn is_enabled(&self) -> bool;
    /// Return the values that identify the current filter design.
    fn get_filter_design(&self) -> FBlockIIRFilterDesign;
    /// Advance the transposed direct-form state by one sample in double precision.
    fn process_one_sample(&self, s1: &mut f64, s2: &mut f64, x: f64) -> f64;
    /// Read one channel's native state as a block-IIR state.
    fn get_state(&self, channel: i32) -> FBlockIIRState;
    /// Write back one channel's state and recent input/output history.
    fn set_state(&mut self, channel: i32, state: FBlockIIRState, history: FBlockIIRHistory);
    /// Process one channel with the filter's own sample loop.
    fn process_unoptimized(
        &mut self,
        channel: i32,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    );
}
