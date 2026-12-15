use crate::block_iir_filter_traits::{
    FBlockIIRFilterDesign, FBlockIIRFilterTraits, FBlockIIRHistory, FBlockIIRState,
};
use crate::filter::FBiquadFilter;
use crate::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};
use std::marker::PhantomData;

/// Transposed direct-form II helpers for second-order filters.
pub mod block_iir {
    use super::FBlockIIRState;

    /// Second-order IIR coefficients normalized so that a0 equals one.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct FCoefficients {
        pub b0: f32,
        pub b1: f32,
        pub b2: f32,
        pub a1: f32,
        pub a2: f32,
    }

    impl Default for FCoefficients {
        /// Create identity filter coefficients.
        fn default() -> Self {
            Self {
                b0: 1.0,
                b1: 0.0,
                b2: 0.0,
                a1: 0.0,
                a2: 0.0,
            }
        }
    }

    /// Advance a transposed direct-form II state by one sample.
    pub fn process_one_sample_transposed(
        coeffs: &FCoefficients,
        s1: &mut f64,
        s2: &mut f64,
        x: f64,
    ) -> f64 {
        let y = coeffs.b0 as f64 * x + *s1;
        *s1 = coeffs.b1 as f64 * x - coeffs.a1 as f64 * y + *s2;
        *s2 = coeffs.b2 as f64 * x - coeffs.a2 as f64 * y;
        y
    }

    /// Convert direct-form I history into transposed direct-form II state.
    pub fn direct_form1_to_transposed_state(
        coeffs: &FCoefficients,
        xz1: f32,
        xz2: f32,
        yz1: f32,
        yz2: f32,
    ) -> FBlockIIRState {
        FBlockIIRState {
            s1: coeffs.b1 * xz1 + coeffs.b2 * xz2 - coeffs.a1 * yz1 - coeffs.a2 * yz2,
            s2: coeffs.b2 * xz1 - coeffs.a2 * yz1,
        }
    }
}

fn vector_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0; 4];
    for ((slot, left), right) in out.iter_mut().zip(a.iter()).zip(b.iter()) {
        *slot = *left * *right;
    }
    out
}

fn vector_add(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0; 4];
    for ((slot, left), right) in out.iter_mut().zip(a.iter()).zip(b.iter()) {
        *slot = *left + *right;
    }
    out
}

fn vector_mul_add(a: [f32; 4], b: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0; 4];
    for (((slot, left), right), addend) in out.iter_mut().zip(a.iter()).zip(b.iter()).zip(c.iter())
    {
        *slot = *left * *right + *addend;
    }
    out
}

fn vector_replicate(value: f32) -> [f32; 4] {
    [value; 4]
}

/// Eight-by-eight block matrix for six-sample second-order filter processing.
#[derive(Clone, Debug)]
pub struct FBlockIIRMatrix {
    columns_lo: [[f32; 4]; 6],
    columns_hi: [[f32; 4]; 8],
    state_residual: [[f32; 4]; 2],
}

impl Default for FBlockIIRMatrix {
    /// Create a zeroed block-IIR matrix.
    fn default() -> Self {
        Self {
            columns_lo: [[0.0; 4]; 6],
            columns_hi: [[0.0; 4]; 8],
            state_residual: [[0.0; 4]; 2],
        }
    }
}

impl FBlockIIRMatrix {
    /// Build the matrix from a sample-step function.
    pub fn build(&mut self, mut step: impl FnMut(&mut f64, &mut f64, f64) -> f64) {
        let mut matrix = [[0.0f64; 8]; 8];
        let mut impulse = [0.0f64; 6];
        let mut impulse_s1 = [0.0f64; 6];
        let mut impulse_s2 = [0.0f64; 6];
        let mut s1 = 0.0;
        let mut s2 = 0.0;
        for index in 0..6 {
            impulse[index] = step(&mut s1, &mut s2, if index == 0 { 1.0 } else { 0.0 });
            impulse_s1[index] = s1;
            impulse_s2[index] = s2;
        }
        for column in 0..6 {
            for row in 0..6 {
                matrix[column][row] = if row >= column {
                    impulse[row - column]
                } else {
                    0.0
                };
            }
            matrix[column][6] = impulse_s1[5 - column];
            matrix[column][7] = impulse_s2[5 - column];
        }
        for state_index in 0..2 {
            let column = 6 + state_index;
            let mut state_s1 = if state_index == 0 { 1.0 } else { 0.0 };
            let mut state_s2 = if state_index == 1 { 1.0 } else { 0.0 };
            for value in &mut matrix[column][..6] {
                *value = step(&mut state_s1, &mut state_s2, 0.0);
            }
            matrix[column][6] = state_s1;
            matrix[column][7] = state_s2;
        }
        for (column, hi) in self.columns_hi.iter_mut().enumerate() {
            for (row, value) in hi.iter_mut().enumerate() {
                *value = matrix[column][row + 4] as f32;
            }
        }
        for (column, values) in matrix.iter().enumerate() {
            if (4..6).contains(&column) {
                continue;
            }
            let mut lo = [0.0f32; 4];
            for (row, value) in lo.iter_mut().enumerate() {
                *value = values[row] as f32;
            }
            let packed_column = if column < 4 { column } else { column - 2 };
            self.columns_lo[packed_column] = lo;
        }
        for (state_index, residual) in self.state_residual.iter_mut().enumerate() {
            let column = 6 + state_index;
            let s1 = matrix[column][6];
            let s2 = matrix[column][7];
            *residual = [
                0.0,
                0.0,
                (s1 - (s1 as f32) as f64) as f32,
                (s2 - (s2 as f32) as f64) as f32,
            ];
        }
    }

    /// Process whole six-frame blocks for one strided channel.
    pub fn process_blocks(
        &self,
        in_out_state: &mut FBlockIIRState,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_blocks: i32,
        stride: i32,
    ) {
        if num_blocks <= 0 {
            return;
        }
        let stride = stride.max(1) as usize;
        let block_stride = 6 * stride;
        let mut s1 = vector_replicate(in_out_state.s1);
        let mut s2 = vector_replicate(in_out_state.s2);
        for block_index in 0..num_blocks as usize {
            let block_base = block_index * block_stride;
            let read = |offset: usize| -> [f32; 4] {
                let value = in_samples.get(block_base + offset).copied().unwrap_or(0.0);
                [value; 4]
            };
            let x0 = read(0);
            let x1 = read(stride);
            let x2 = read(2 * stride);
            let x3 = read(3 * stride);
            let x4 = read(4 * stride);
            let x5 = read(5 * stride);
            let mut lo = vector_mul(x0, self.columns_lo[0]);
            lo = vector_mul_add(x1, self.columns_lo[1], lo);
            lo = vector_mul_add(x2, self.columns_lo[2], lo);
            lo = vector_mul_add(x3, self.columns_lo[3], lo);
            lo = vector_mul_add(s1, self.columns_lo[4], lo);
            lo = vector_mul_add(s2, self.columns_lo[5], lo);
            let mut hi = vector_mul(x0, self.columns_hi[0]);
            hi = vector_mul_add(x1, self.columns_hi[1], hi);
            hi = vector_mul_add(x2, self.columns_hi[2], hi);
            hi = vector_mul_add(x3, self.columns_hi[3], hi);
            hi = vector_mul_add(x4, self.columns_hi[4], hi);
            hi = vector_mul_add(x5, self.columns_hi[5], hi);
            let hi_s1 = vector_mul_add(s1, self.columns_hi[6], hi);
            let hi_s2 = vector_mul(s2, self.columns_hi[7]);
            let residual = vector_add(
                vector_mul(s1, self.state_residual[0]),
                vector_mul(s2, self.state_residual[1]),
            );
            hi = vector_add(vector_add(hi_s1, hi_s2), residual);
            for (lane, value) in lo.iter().enumerate() {
                if let Some(slot) = out_samples.get_mut(block_base + lane * stride) {
                    *slot = *value;
                }
            }
            if let Some(slot) = out_samples.get_mut(block_base + 4 * stride) {
                *slot = hi[0];
            }
            if let Some(slot) = out_samples.get_mut(block_base + 5 * stride) {
                *slot = hi[1];
            }
            s1 = vector_replicate(hi[2]);
            s2 = vector_replicate(hi[3]);
        }
        in_out_state.s1 = s1[0];
        in_out_state.s2 = s2[0];
    }
}

/// Block-processing wrapper for an existing second-order filter.
pub struct TBlockIIRFilter<F: FBlockIIRFilterTraits> {
    matrix: FBlockIIRMatrix,
    cached_design: FBlockIIRFilterDesign,
    filter_marker: PhantomData<F>,
}

impl<F: FBlockIIRFilterTraits> Default for TBlockIIRFilter<F> {
    /// Create an empty block-IIR filter cache.
    fn default() -> Self {
        Self {
            matrix: FBlockIIRMatrix::default(),
            cached_design: Vec::new(),
            filter_marker: PhantomData,
        }
    }
}

impl<F: FBlockIIRFilterTraits> TBlockIIRFilter<F> {
    /// Process a mono or interleaved buffer using six-frame matrix blocks.
    pub fn process_audio(
        &mut self,
        filter: &mut F,
        in_buffer: &[f32],
        in_num_samples: i32,
        out_buffer: &mut [f32],
    ) {
        if !filter.is_enabled() {
            return;
        }
        let num_channels = filter.get_num_channels();
        if num_channels <= 0 || in_num_samples <= 0 {
            return;
        }
        let num_frames = in_num_samples / num_channels;
        if num_frames >= 6 {
            self.update_matrix(filter);
        }
        for channel in 0..num_channels {
            self.process_channel(
                filter,
                channel,
                in_buffer,
                out_buffer,
                num_frames,
                num_channels,
            );
        }
    }

    /// Rebuild the matrix when the filter design changes.
    fn update_matrix(&mut self, filter: &F) {
        let design = filter.get_filter_design();
        assert!(
            !design.is_empty(),
            "Block IIR filter design must not be empty"
        );
        if design != self.cached_design {
            self.matrix
                .build(|s1, s2, x| filter.process_one_sample(s1, s2, x));
            self.cached_design = design;
        }
    }

    /// Process whole blocks and the remainder for one channel.
    fn process_channel(
        &mut self,
        filter: &mut F,
        channel: i32,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    ) {
        let channel_index = channel.max(0) as usize;
        if channel_index >= in_samples.len() || channel_index >= out_samples.len() {
            return;
        }
        let num_blocks = num_frames / 6;
        let num_block_frames = num_blocks * 6;
        if num_blocks > 0 {
            let stride_usize = stride.max(1) as usize;
            let last = (num_block_frames as usize - 1) * stride_usize;
            let second_last = (num_block_frames as usize - 2) * stride_usize;
            let in_channel = &in_samples[channel_index..];
            let x1 = in_channel.get(last).copied().unwrap_or(0.0);
            let x2 = in_channel.get(second_last).copied().unwrap_or(0.0);
            let mut state = filter.get_state(channel);
            let Some(out_channel) = out_samples.get_mut(channel_index..) else {
                return;
            };
            self.matrix
                .process_blocks(&mut state, in_channel, out_channel, num_blocks, stride);
            let y1 = out_channel.get(last).copied().unwrap_or(0.0);
            let y2 = out_channel.get(second_last).copied().unwrap_or(0.0);
            filter.set_state(channel, state, FBlockIIRHistory { x1, x2, y1, y2 });
        }
        if num_block_frames < num_frames {
            let offset = channel_index + num_block_frames as usize * stride.max(1) as usize;
            let Some(in_tail) = in_samples.get(offset..) else {
                return;
            };
            let Some(out_tail) = out_samples.get_mut(offset..) else {
                return;
            };
            filter.process_unoptimized(
                channel,
                in_tail,
                out_tail,
                num_frames - num_block_frames,
                stride,
            );
        }
    }
}

impl FBlockIIRFilterTraits for FBiquadFilter {
    /// Return the filter channel count.
    fn get_num_channels(&self) -> i32 {
        FBiquadFilter::get_num_channels(self) as i32
    }

    /// Return whether the biquad filter is enabled.
    fn is_enabled(&self) -> bool {
        self.block_iir_is_enabled()
    }

    /// Return the installed biquad coefficients.
    fn get_filter_design(&self) -> FBlockIIRFilterDesign {
        self.get_coefficients()
            .map(|coefficients| coefficients.to_vec())
            .unwrap_or_default()
    }

    /// Advance a transposed direct-form II biquad state by one sample.
    fn process_one_sample(&self, s1: &mut f64, s2: &mut f64, x: f64) -> f64 {
        let coefficients = self.get_coefficients().unwrap_or([1.0, 0.0, 0.0, 0.0, 0.0]);
        let transposed = block_iir::FCoefficients {
            b0: coefficients[0],
            b1: coefficients[1],
            b2: coefficients[2],
            a1: coefficients[3],
            a2: coefficients[4],
        };
        block_iir::process_one_sample_transposed(&transposed, s1, s2, x)
    }

    /// Read one channel's direct-form history as transposed state.
    fn get_state(&self, channel: i32) -> FBlockIIRState {
        let channel = channel.max(0) as usize;
        let coefficients = self.get_coefficients().unwrap_or([1.0, 0.0, 0.0, 0.0, 0.0]);
        let transposed = block_iir::FCoefficients {
            b0: coefficients[0],
            b1: coefficients[1],
            b2: coefficients[2],
            a1: coefficients[3],
            a2: coefficients[4],
        };
        let Some(state) = self.block_iir_get_state(channel) else {
            return FBlockIIRState::default();
        };
        block_iir::direct_form1_to_transposed_state(
            &transposed,
            state[0],
            state[1],
            state[2],
            state[3],
        )
    }

    /// Write history back into the direct-form biquad state.
    fn set_state(&mut self, channel: i32, _state: FBlockIIRState, history: FBlockIIRHistory) {
        self.block_iir_set_state(
            channel.max(0) as usize,
            [history.x1, history.x2, history.y1, history.y2],
        );
    }

    /// Process one channel with the biquad's own sample loop.
    fn process_unoptimized(
        &mut self,
        channel: i32,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    ) {
        self.block_iir_process_unoptimized(
            channel.max(0) as usize,
            in_samples,
            out_samples,
            num_frames,
            stride,
        );
    }
}

impl FBlockIIRFilterTraits for FInterpolatedLPF {
    /// Return the filter channel count.
    fn get_num_channels(&self) -> i32 {
        self.block_iir_num_channels() as i32
    }

    /// Return whether the low-pass coefficient is non-interpolating.
    fn is_enabled(&self) -> bool {
        self.block_iir_is_enabled()
    }

    /// Return the current low-pass coefficient.
    fn get_filter_design(&self) -> FBlockIIRFilterDesign {
        vec![self.block_iir_b1_curr()]
    }

    /// Advance a low-pass delay state by one sample.
    fn process_one_sample(&self, s1: &mut f64, s2: &mut f64, x: f64) -> f64 {
        let y = x + self.block_iir_b1_curr() as f64 * (*s1 - x);
        *s1 = y;
        *s2 = 0.0;
        y
    }

    /// Read one channel's low-pass delay state.
    fn get_state(&self, channel: i32) -> FBlockIIRState {
        FBlockIIRState {
            s1: self
                .block_iir_get_z1(channel.max(0) as usize)
                .unwrap_or(0.0),
            s2: 0.0,
        }
    }

    /// Write the low-pass delay state back.
    fn set_state(&mut self, channel: i32, state: FBlockIIRState, _history: FBlockIIRHistory) {
        self.block_iir_set_z1(channel.max(0) as usize, state.s1);
    }

    /// Process one channel with the low-pass sample loop.
    fn process_unoptimized(
        &mut self,
        channel: i32,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    ) {
        self.block_iir_process_unoptimized(
            channel.max(0) as usize,
            in_samples,
            out_samples,
            num_frames,
            stride,
        );
    }
}

impl FBlockIIRFilterTraits for FInterpolatedHPF {
    /// Return the filter channel count.
    fn get_num_channels(&self) -> i32 {
        self.block_iir_num_channels() as i32
    }

    /// Return whether the high-pass coefficient is non-interpolating.
    fn is_enabled(&self) -> bool {
        self.block_iir_is_enabled()
    }

    /// Return the current high-pass coefficient.
    fn get_filter_design(&self) -> FBlockIIRFilterDesign {
        vec![self.block_iir_a0_curr()]
    }

    /// Advance a high-pass delay state by one sample.
    fn process_one_sample(&self, s1: &mut f64, s2: &mut f64, x: f64) -> f64 {
        let v = (x - *s1) * self.block_iir_a0_curr() as f64;
        let low_pass = v + *s1;
        *s1 = v + low_pass;
        *s2 = 0.0;
        x - low_pass
    }

    /// Read one channel's high-pass delay state.
    fn get_state(&self, channel: i32) -> FBlockIIRState {
        FBlockIIRState {
            s1: self
                .block_iir_get_z1(channel.max(0) as usize)
                .unwrap_or(0.0),
            s2: 0.0,
        }
    }

    /// Write the high-pass delay state back.
    fn set_state(&mut self, channel: i32, state: FBlockIIRState, _history: FBlockIIRHistory) {
        self.block_iir_set_z1(channel.max(0) as usize, state.s1);
    }

    /// Process one channel with the high-pass sample loop.
    fn process_unoptimized(
        &mut self,
        channel: i32,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    ) {
        self.block_iir_process_unoptimized(
            channel.max(0) as usize,
            in_samples,
            out_samples,
            num_frames,
            stride,
        );
    }
}
