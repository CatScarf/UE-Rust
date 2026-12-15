use crate::bounding_volume::FAABB3;

/// Bucket histogram helper for collision statistics.
#[derive(Clone, Debug)]
pub struct FStatHelper {
    pub bucket_count: [i32; 8],
}

impl Default for FStatHelper {
    /// Construct an empty statistics bucket histogram.
    fn default() -> Self {
        Self {
            bucket_count: [0; 8],
        }
    }
}

impl FStatHelper {
    /// Record one sample in the bucket matching its count.
    pub fn record(&mut self, count: i32) {
        let bucket = (count.max(0) as usize).min(self.bucket_count.len() - 1);
        self.bucket_count[bucket] += 1;
    }

    /// Return the total number of recorded samples.
    pub fn total(&self) -> i32 {
        self.bucket_count.iter().sum()
    }
}

/// Collision statistics accumulator for one solver step.
#[derive(Clone, Debug, Default)]
pub struct FStatDataImp {
    pub count_np: i32,
    pub rejected_np: i32,
    pub simulated_particles: i32,
    pub num_potentials: i32,
    pub broadphase_potentials: FStatHelper,
    pub narrow_phase_skipped: FStatHelper,
    pub narrow_phase_performed: FStatHelper,
    pub narrow_phase_rejected: FStatHelper,
    pub bounds_distribution: FStatHelper,
}

impl FStatDataImp {
    /// Increment the simulated particle count.
    pub fn increment_simulated_particles(&mut self) {
        self.simulated_particles += 1;
    }

    /// Record one particle bounds box in the bounds distribution.
    pub fn record_bounds_data(&mut self, box_bounds: FAABB3) {
        let extent = (box_bounds.max[0] - box_bounds.min[0])
            .max(box_bounds.max[1] - box_bounds.min[1])
            .max(box_bounds.max[2] - box_bounds.min[2]);
        self.bounds_distribution
            .record((extent * 100.).round() as i32);
    }

    /// Record the number of broad phase potential pairs.
    pub fn record_broadphase_potentials(&mut self, num: i32) {
        self.num_potentials += num;
        self.broadphase_potentials.record(num);
    }

    /// Increment the narrow phase constraint count.
    pub fn increment_count_np(&mut self, count: i32) {
        self.count_np += count;
        self.narrow_phase_performed.record(count);
    }

    /// Increment the narrow phase rejected constraint count.
    pub fn increment_rejected_np(&mut self) {
        self.rejected_np += 1;
        let rejected = self.rejected_np;
        self.narrow_phase_rejected.record(rejected);
    }

    /// Finalize any per-step derived data.
    pub fn finalize_data(&mut self) {}
}

/// Optional per-step collision statistics collected during collision detection.
#[derive(Clone, Debug, Default)]
pub struct FStatData {
    stat_imp: Option<FStatDataImp>,
}

impl FStatData {
    /// Construct statistics data, optionally collecting samples.
    pub fn new(gather_stats: bool) -> Self {
        Self {
            stat_imp: if gather_stats {
                Some(FStatDataImp::default())
            } else {
                None
            },
        }
    }

    /// Report whether statistics collection is enabled.
    pub fn is_enabled(&self) -> bool {
        self.stat_imp.is_some()
    }

    /// Borrow the collected statistics when enabled.
    pub fn get_stat_imp(&self) -> Option<&FStatDataImp> {
        self.stat_imp.as_ref()
    }

    /// Increment the simulated particle count when enabled.
    pub fn increment_simulated_particles(&mut self) {
        if let Some(stat) = &mut self.stat_imp {
            stat.increment_simulated_particles();
        }
    }

    /// Record one particle bounds box when enabled.
    pub fn record_bounds_data(&mut self, box_bounds: FAABB3) {
        if let Some(stat) = &mut self.stat_imp {
            stat.record_bounds_data(box_bounds);
        }
    }

    /// Record the number of broad phase potential pairs when enabled.
    pub fn record_broadphase_potentials(&mut self, num: i32) {
        if let Some(stat) = &mut self.stat_imp {
            stat.record_broadphase_potentials(num);
        }
    }

    /// Increment the narrow phase constraint count when enabled.
    pub fn increment_count_np(&mut self, count: i32) {
        if let Some(stat) = &mut self.stat_imp {
            stat.increment_count_np(count);
        }
    }

    /// Increment the narrow phase rejected count when enabled.
    pub fn increment_rejected_np(&mut self) {
        if let Some(stat) = &mut self.stat_imp {
            stat.increment_rejected_np();
        }
    }

    /// Finalize collected statistics when enabled.
    pub fn finalize_data(&mut self) {
        if let Some(stat) = &mut self.stat_imp {
            stat.finalize_data();
        }
    }
}
