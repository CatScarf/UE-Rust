/// Baseline comparison verdict matching `FNiagaraPerfBaselineStats::EComparisonResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EPerfComparisonResult {
    Good = 0,
    Poor = 1,
    Bad = 2,
    #[default]
    Unknown = 3,
}

/// Threshold ratios used by `FNiagaraPerfBaselineStats::compare_scalar`.
pub const PERF_BASELINE_GOOD_THRESHOLD: f32 = 1.1;
pub const PERF_BASELINE_POOR_THRESHOLD: f32 = 1.5;

/// Per-instance GameThread and RenderThread performance baseline statistics (microseconds).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraPerfBaselineStats {
    pub per_instance_avg_gt: f32,
    pub per_instance_avg_rt: f32,
    pub per_instance_max_gt: f32,
    pub per_instance_max_rt: f32,
}

/// Detailed comparison breakdown returned by `FNiagaraPerfBaselineStats::compare_detailed`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FPerfBaselineComparison {
    pub overall: EPerfComparisonResult,
    pub ratios: FNiagaraPerfBaselineStats,
    pub gt_avg_result: EPerfComparisonResult,
    pub gt_max_result: EPerfComparisonResult,
    pub rt_avg_result: EPerfComparisonResult,
    pub rt_max_result: EPerfComparisonResult,
}

impl FNiagaraPerfBaselineStats {
    /// Return whether all 4 timing statistics are strictly positive.
    pub fn is_valid(&self) -> bool {
        self.per_instance_avg_gt > 0.0
            && self.per_instance_avg_rt > 0.0
            && self.per_instance_max_gt > 0.0
            && self.per_instance_max_rt > 0.0
    }

    /// Compare one timing metric against a baseline and return `(result, ratio)`.
    pub fn compare_scalar(stat: f32, baseline: f32) -> (EPerfComparisonResult, f32) {
        if stat <= 0.0 || baseline <= 0.0 {
            return (EPerfComparisonResult::Unknown, 0.0);
        }
        let ratio = stat / baseline;
        let result = if ratio <= PERF_BASELINE_GOOD_THRESHOLD {
            EPerfComparisonResult::Good
        } else if ratio <= PERF_BASELINE_POOR_THRESHOLD {
            EPerfComparisonResult::Poor
        } else {
            EPerfComparisonResult::Bad
        };
        (result, ratio)
    }

    /// Compare all 4 GT/RT Avg/Max metrics against `baseline`.
    pub fn compare_detailed(stat: &Self, baseline: &Self) -> FPerfBaselineComparison {
        if !stat.is_valid() || !baseline.is_valid() {
            return FPerfBaselineComparison::default();
        }
        let (gt_avg_result, r_gt_avg) =
            Self::compare_scalar(stat.per_instance_avg_gt, baseline.per_instance_avg_gt);
        let (gt_max_result, r_gt_max) =
            Self::compare_scalar(stat.per_instance_max_gt, baseline.per_instance_max_gt);
        let (rt_avg_result, r_rt_avg) =
            Self::compare_scalar(stat.per_instance_avg_rt, baseline.per_instance_avg_rt);
        let (rt_max_result, r_rt_max) =
            Self::compare_scalar(stat.per_instance_max_rt, baseline.per_instance_max_rt);

        let overall = gt_avg_result
            .max(gt_max_result)
            .max(rt_avg_result)
            .max(rt_max_result);
        FPerfBaselineComparison {
            overall,
            ratios: Self {
                per_instance_avg_gt: r_gt_avg,
                per_instance_avg_rt: r_rt_avg,
                per_instance_max_gt: r_gt_max,
                per_instance_max_rt: r_rt_max,
            },
            gt_avg_result,
            gt_max_result,
            rt_avg_result,
            rt_max_result,
        }
    }

    /// Return human-readable display text matching `GetComparisonResultText`.
    pub const fn comparison_result_text(result: EPerfComparisonResult) -> &'static str {
        match result {
            EPerfComparisonResult::Good => "Good",
            EPerfComparisonResult::Poor => "Poor",
            EPerfComparisonResult::Bad => "Bad",
            EPerfComparisonResult::Unknown => "Unknown",
        }
    }

    /// Return linear RGBA indicator color matching `GetComparisonResultColor`.
    pub const fn comparison_result_color(result: EPerfComparisonResult) -> [f32; 4] {
        match result {
            EPerfComparisonResult::Good => [0.0, 1.0, 0.0, 1.0],
            EPerfComparisonResult::Poor => [1.0, 0.5, 0.0, 1.0],
            EPerfComparisonResult::Bad => [1.0, 0.0, 0.0, 1.0],
            EPerfComparisonResult::Unknown => [0.5, 0.5, 0.5, 1.0],
        }
    }
}

/// Frame-by-frame accumulator producing `FNiagaraPerfBaselineStats`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraPerfBaselineAccumulator {
    sample_count: u64,
    sum_gt_us: f64,
    sum_rt_us: f64,
    max_gt_us: f32,
    max_rt_us: f32,
}

impl FNiagaraPerfBaselineAccumulator {
    /// Record one frame's per-instance GameThread and RenderThread microseconds.
    pub fn record_frame(&mut self, gt_us_per_instance: f32, rt_us_per_instance: f32) {
        self.sample_count += 1;
        self.sum_gt_us += f64::from(gt_us_per_instance.max(0.0));
        self.sum_rt_us += f64::from(rt_us_per_instance.max(0.0));
        self.max_gt_us = self.max_gt_us.max(gt_us_per_instance);
        self.max_rt_us = self.max_rt_us.max(rt_us_per_instance);
    }

    /// Finalize accumulated samples into `FNiagaraPerfBaselineStats`.
    pub fn finalize_stats(&self) -> FNiagaraPerfBaselineStats {
        if self.sample_count == 0 {
            return FNiagaraPerfBaselineStats::default();
        }
        let inv = 1.0 / (self.sample_count as f64);
        FNiagaraPerfBaselineStats {
            per_instance_avg_gt: (self.sum_gt_us * inv) as f32,
            per_instance_avg_rt: (self.sum_rt_us * inv) as f32,
            per_instance_max_gt: self.max_gt_us,
            per_instance_max_rt: self.max_rt_us,
        }
    }
}

/// Basic baseline controller spawning `num_instances` over `test_duration` seconds (`UNiagaraBaselineController_Basic`).
#[derive(Clone, Debug)]
pub struct UNiagaraBaselineControllerBasic {
    pub test_duration: f32,
    pub num_instances: i32,
    pub elapsed_seconds: f32,
    pub active_instances: i32,
    pub completed_stats: Option<FNiagaraPerfBaselineStats>,
    accumulator: FNiagaraPerfBaselineAccumulator,
}

impl Default for UNiagaraBaselineControllerBasic {
    /// Construct a basic controller matching UE 6 defaults (`TestDuration = 5.0`, `NumInstances = 1`).
    fn default() -> Self {
        Self {
            test_duration: 5.0,
            num_instances: 1,
            elapsed_seconds: 0.0,
            active_instances: 0,
            completed_stats: None,
            accumulator: FNiagaraPerfBaselineAccumulator::default(),
        }
    }
}

impl UNiagaraBaselineControllerBasic {
    /// Begin a baseline run, spawning `num_instances`.
    pub fn on_begin_test(&mut self) {
        self.elapsed_seconds = 0.0;
        self.active_instances = self.num_instances.max(1);
        self.completed_stats = None;
        self.accumulator = FNiagaraPerfBaselineAccumulator::default();
    }

    /// Advance the test by `delta_time` and record frame timings; returns `true` while still running.
    pub fn on_tick_test(&mut self, delta_time: f32, gt_us: f32, rt_us: f32) -> bool {
        self.elapsed_seconds += delta_time.max(0.0);
        self.accumulator.record_frame(gt_us, rt_us);
        if self.elapsed_seconds >= self.test_duration {
            let stats = self.accumulator.finalize_stats();
            self.on_end_test(stats);
            false
        } else {
            true
        }
    }

    /// Finalize the test, storing completed stats and clearing active instances.
    pub fn on_end_test(&mut self, stats: FNiagaraPerfBaselineStats) {
        self.completed_stats = Some(stats);
        self.active_instances = 0;
    }
}
