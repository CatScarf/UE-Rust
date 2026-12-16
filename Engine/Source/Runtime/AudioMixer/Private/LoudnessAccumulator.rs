/// BS.1770 loudness conversion helpers and gating constants.
pub mod bs1770 {
    pub const ABSOLUTE_GATE_LUFS: f32 = -70.0;
    pub const MIN_LUFS: f32 = -144.0;

    /// Convert a K-weighted mean square to loudness in LUFS.
    pub fn mean_square_to_lufs(in_weighted_mean_square: f64) -> f32 {
        if in_weighted_mean_square <= 0.0 {
            return MIN_LUFS;
        }
        let lufs = -0.691 + 10.0 * in_weighted_mean_square.log10();
        (lufs as f32).max(MIN_LUFS)
    }

    /// Convert loudness in LUFS to K-weighted mean square.
    pub fn lufs_to_mean_square(in_lufs: f32) -> f64 {
        10.0f64.powf((in_lufs as f64 + 0.691) / 10.0)
    }
}

/// Sliding window that derives momentary and short-term loudness means.
#[derive(Clone, Debug)]
pub struct FLoudnessSlidingWindow {
    history: [f64; Self::NUM_SHORT_TERM_BLOCKS],
    write_index: usize,
    num_blocks: usize,
}

impl Default for FLoudnessSlidingWindow {
    /// Create an empty sliding loudness window.
    fn default() -> Self {
        Self {
            history: [0.0; Self::NUM_SHORT_TERM_BLOCKS],
            write_index: 0,
            num_blocks: 0,
        }
    }
}

impl FLoudnessSlidingWindow {
    pub const NUM_MOMENTARY_BLOCKS: usize = 4;
    pub const NUM_SHORT_TERM_BLOCKS: usize = 30;

    /// Reset every stored block and cursor.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Add one block's K-weighted mean square.
    pub fn add_block(&mut self, in_weighted_mean_square: f64) {
        self.history[self.write_index] = in_weighted_mean_square;
        self.write_index = (self.write_index + 1) % Self::NUM_SHORT_TERM_BLOCKS;
        self.num_blocks = (self.num_blocks + 1).min(Self::NUM_SHORT_TERM_BLOCKS);
    }

    /// Return the mean square of the most recent momentary blocks.
    pub fn get_momentary_mean_square(&self) -> f64 {
        self.get_mean_of_most_recent(Self::NUM_MOMENTARY_BLOCKS)
    }

    /// Return the mean square of the most recent short-term blocks.
    pub fn get_short_term_mean_square(&self) -> f64 {
        self.get_mean_of_most_recent(Self::NUM_SHORT_TERM_BLOCKS)
    }

    /// Return whether enough blocks exist for a momentary result.
    pub fn is_momentary_valid(&self) -> bool {
        self.num_blocks >= Self::NUM_MOMENTARY_BLOCKS
    }

    /// Return whether enough blocks exist for a short-term result.
    pub fn is_short_term_valid(&self) -> bool {
        self.num_blocks >= Self::NUM_SHORT_TERM_BLOCKS
    }

    /// Average the requested number of most recent blocks.
    fn get_mean_of_most_recent(&self, in_num_blocks: usize) -> f64 {
        let num_to_average = in_num_blocks.min(self.num_blocks);
        if num_to_average == 0 {
            return 0.0;
        }
        let mut sum = 0.0;
        for offset in 1..=num_to_average {
            let index = (self.write_index + Self::NUM_SHORT_TERM_BLOCKS - offset)
                % Self::NUM_SHORT_TERM_BLOCKS;
            sum += self.history[index];
        }
        sum / num_to_average as f64
    }
}

/// Histogram of gated loudness measurements in 0.1 LU bins.
#[derive(Clone, Debug)]
pub struct FLoudnessHistogram {
    bin_counts: [u32; Self::NUM_BINS],
    num_measurements: i64,
    total_mean_square: f64,
    top_bin_mean_square_sum: f64,
}

impl Default for FLoudnessHistogram {
    /// Create an empty loudness histogram.
    fn default() -> Self {
        Self {
            bin_counts: [0; Self::NUM_BINS],
            num_measurements: 0,
            total_mean_square: 0.0,
            top_bin_mean_square_sum: 0.0,
        }
    }
}

impl FLoudnessHistogram {
    pub const BIN_WIDTH_LU: f32 = 0.1;
    pub const MAX_LUFS: f32 = 30.0;
    pub const NUM_BINS: usize = 1000;

    /// Reset every histogram bin and accumulator.
    pub fn reset(&mut self) {
        self.bin_counts.fill(0);
        self.num_measurements = 0;
        self.total_mean_square = 0.0;
        self.top_bin_mean_square_sum = 0.0;
    }

    /// Add one measurement and return the selected bin when it passes the gate.
    pub fn add(&mut self, in_weighted_mean_square: f64) -> Option<usize> {
        let absolute_gate = bs1770::lufs_to_mean_square(bs1770::ABSOLUTE_GATE_LUFS);
        if !in_weighted_mean_square.is_finite() || in_weighted_mean_square <= absolute_gate {
            return None;
        }
        let lufs = bs1770::mean_square_to_lufs(in_weighted_mean_square);
        let bin_index = (((lufs - bs1770::ABSOLUTE_GATE_LUFS) / Self::BIN_WIDTH_LU).floor() as i32)
            .clamp(0, Self::NUM_BINS as i32 - 1) as usize;
        self.bin_counts[bin_index] += 1;
        if bin_index == Self::NUM_BINS - 1 {
            self.top_bin_mean_square_sum += in_weighted_mean_square;
        }
        self.num_measurements += 1;
        self.total_mean_square += in_weighted_mean_square;
        Some(bin_index)
    }

    /// Return the number of measurements above the absolute gate.
    pub fn get_num_measurements(&self) -> i64 {
        self.num_measurements
    }

    /// Compute loudness range from the 95th and 10th gated percentiles.
    pub fn compute_loudness_range(&self) -> Option<f32> {
        if self.num_measurements == 0 {
            return None;
        }
        let relative_gate_lufs = self.compute_relative_gate_lufs(-20.0);
        let mut gated_count = 0.0;
        for bin_index in 0..Self::NUM_BINS {
            gated_count += self.get_gated_bin_count(bin_index, relative_gate_lufs);
        }
        if gated_count <= 0.0 {
            return None;
        }
        let low_rank = (0.10 * (gated_count - 1.0)).round();
        let high_rank = (0.95 * (gated_count - 1.0)).round();
        let mut low_lufs = None;
        let mut high_lufs = None;
        let mut cumulative_count = 0.0;
        for bin_index in 0..Self::NUM_BINS {
            if high_lufs.is_some() {
                break;
            }
            let gated_bin_count = self.get_gated_bin_count(bin_index, relative_gate_lufs);
            if gated_bin_count <= 0.0 {
                continue;
            }
            cumulative_count += gated_bin_count;
            if low_lufs.is_none() && cumulative_count > low_rank {
                low_lufs = Some(self.get_bin_loudness(bin_index));
            }
            if cumulative_count > high_rank {
                high_lufs = Some(self.get_bin_loudness(bin_index));
            }
        }
        match (high_lufs, low_lufs) {
            (Some(high), Some(low)) => Some(high - low),
            _ => None,
        }
    }

    /// Compute the relative gate loudness from the overall mean.
    fn compute_relative_gate_lufs(&self, in_relative_gate_lu: f32) -> f32 {
        if self.num_measurements == 0 {
            return bs1770::MIN_LUFS;
        }
        bs1770::mean_square_to_lufs(self.total_mean_square / self.num_measurements as f64)
            + in_relative_gate_lu
    }

    /// Return the lower loudness edge of one bin.
    fn get_bin_lower_lufs(in_bin_index: usize) -> f32 {
        bs1770::ABSOLUTE_GATE_LUFS + in_bin_index as f32 * Self::BIN_WIDTH_LU
    }

    /// Return the representative loudness of one bin.
    fn get_bin_loudness(&self, in_bin_index: usize) -> f32 {
        if in_bin_index == Self::NUM_BINS - 1 {
            let count = self.bin_counts[in_bin_index];
            if count == 0 {
                return bs1770::MIN_LUFS;
            }
            return bs1770::mean_square_to_lufs(self.top_bin_mean_square_sum / count as f64);
        }
        Self::get_bin_lower_lufs(in_bin_index) + 0.5 * Self::BIN_WIDTH_LU
    }

    /// Return the fraction of one bin above a relative gate.
    fn get_gated_bin_count(&self, in_bin_index: usize, relative_gate_lufs: f32) -> f64 {
        let fraction_above_gate = ((Self::get_bin_lower_lufs(in_bin_index) + Self::BIN_WIDTH_LU
            - relative_gate_lufs)
            / Self::BIN_WIDTH_LU)
            .clamp(0.0, 1.0);
        fraction_above_gate as f64 * self.bin_counts[in_bin_index] as f64
    }
}

/// Loudness histogram that also sums mean squares for gated integrated loudness.
#[derive(Clone, Debug)]
pub struct FGatedLoudnessHistogram {
    histogram: FLoudnessHistogram,
    bin_mean_square_sums: [f64; FLoudnessHistogram::NUM_BINS],
}

impl Default for FGatedLoudnessHistogram {
    /// Create an empty gated loudness histogram.
    fn default() -> Self {
        Self {
            histogram: FLoudnessHistogram::default(),
            bin_mean_square_sums: [0.0; FLoudnessHistogram::NUM_BINS],
        }
    }
}

impl FGatedLoudnessHistogram {
    /// Reset both the base histogram and per-bin mean-square sums.
    pub fn reset(&mut self) {
        self.histogram.reset();
        self.bin_mean_square_sums.fill(0.0);
    }

    /// Add one measurement to the base histogram and its bin sum.
    pub fn add(&mut self, in_weighted_mean_square: f64) {
        if let Some(bin_index) = self.histogram.add(in_weighted_mean_square) {
            self.bin_mean_square_sums[bin_index] += in_weighted_mean_square;
        }
    }

    /// Return the integrated loudness with the -10 LU relative gate.
    pub fn compute_gated_loudness(&self) -> Option<f32> {
        if self.histogram.num_measurements == 0 {
            return None;
        }
        let relative_gate_mean_square =
            self.histogram.total_mean_square / self.histogram.num_measurements as f64 * 0.1;
        let mut gated_sum = 0.0;
        let mut gated_count = 0u64;
        for bin_index in 0..FLoudnessHistogram::NUM_BINS {
            let bin_count = self.histogram.bin_counts[bin_index] as f64;
            if self.histogram.bin_counts[bin_index] > 0
                && self.bin_mean_square_sums[bin_index] > relative_gate_mean_square * bin_count
            {
                gated_sum += self.bin_mean_square_sums[bin_index];
                gated_count += self.histogram.bin_counts[bin_index] as u64;
            }
        }
        if gated_count == 0 {
            return None;
        }
        Some(bs1770::mean_square_to_lufs(gated_sum / gated_count as f64))
    }

    /// Delegate loudness range computation to the base histogram.
    pub fn compute_loudness_range(&self) -> Option<f32> {
        self.histogram.compute_loudness_range()
    }
}
