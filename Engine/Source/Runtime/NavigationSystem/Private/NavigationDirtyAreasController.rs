use crate::navigation_system_types::FNavBox;

/// Dirty area invalidation flags matching UE 6 ENavigationDirtyFlag.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FNavigationDirtyFlags(pub u8);

impl FNavigationDirtyFlags {
    pub const NONE: Self = Self(0);
    pub const GEOMETRY: Self = Self(1 << 0);
    pub const DYNAMIC_MODIFIER: Self = Self(1 << 1);
    pub const USE_AGENT_HEIGHT: Self = Self(1 << 2);
    pub const NAVIGATION_BOUNDS: Self = Self(1 << 3);
    pub const ALL: Self = Self(0x0F);
}

/// Invalidated world region queued for navmesh tile rebuild matching UE 6 FNavigationDirtyArea.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavigationDirtyArea {
    pub bounds: FNavBox,
    pub flags: FNavigationDirtyFlags,
    pub source_id: u64,
}

/// Accumulates and flushes dirty navigation regions on a configurable tick rate matching UE 6 FNavigationDirtyAreasController.
#[derive(Debug, Clone)]
pub struct FNavigationDirtyAreasController {
    pub dirty_areas: Vec<FNavigationDirtyArea>,
    pub dirty_areas_update_freq: f32,
    pub dirty_areas_update_time: f32,
    pub can_accumulate_dirty_areas: bool,
    pub use_world_partitioned_dynamic_mode: bool,
    pub is_suppressing_dirty_areas: bool,
}

impl Default for FNavigationDirtyAreasController {
    /// Construct a dirty-areas controller with UE 6 default `60 Hz` update frequency.
    fn default() -> Self {
        Self {
            dirty_areas: Vec::new(),
            dirty_areas_update_freq: 60.0,
            dirty_areas_update_time: 0.0,
            can_accumulate_dirty_areas: true,
            use_world_partitioned_dynamic_mode: false,
            is_suppressing_dirty_areas: false,
        }
    }
}

impl FNavigationDirtyAreasController {
    /// Record a dirty region when accumulation is enabled and bounds are valid.
    pub fn add_area(
        &mut self,
        bounds: FNavBox,
        flags: FNavigationDirtyFlags,
        source_id: u64,
    ) -> bool {
        if !self.can_accumulate_dirty_areas || self.is_suppressing_dirty_areas || !bounds.is_valid {
            return false;
        }
        self.dirty_areas.push(FNavigationDirtyArea {
            bounds,
            flags,
            source_id,
        });
        true
    }

    /// Force dirty regions to flush on the very next `tick` call.
    pub fn force_rebuild_on_next_tick(&mut self) {
        let min_time = if self.dirty_areas_update_freq > 0.0 {
            1.0 / self.dirty_areas_update_freq
        } else {
            0.0
        };
        self.dirty_areas_update_time = self.dirty_areas_update_time.max(min_time);
    }

    /// Advance elapsed timer and drain dirty areas (clipped against optional invoker `seed_bounds`) when ready.
    pub fn tick(
        &mut self,
        delta_seconds: f32,
        seed_bounds: Option<&[FNavBox]>,
        force_rebuilding: bool,
    ) -> Vec<FNavigationDirtyArea> {
        self.dirty_areas_update_time += delta_seconds;
        let ready = force_rebuilding
            || (self.dirty_areas_update_freq > 0.0
                && self.dirty_areas_update_time >= (1.0 / self.dirty_areas_update_freq));
        if self.dirty_areas.is_empty() || !ready {
            return Vec::new();
        }
        let mut flushed = Vec::with_capacity(self.dirty_areas.len());
        for area in self.dirty_areas.drain(..) {
            if !area.bounds.is_valid {
                continue;
            }
            if let Some(seeds) = seed_bounds
                && !seeds.is_empty()
            {
                for seed in seeds {
                    if let Some(overlap) = overlap_boxes(&area.bounds, seed) {
                        flushed.push(FNavigationDirtyArea {
                            bounds: overlap,
                            flags: area.flags,
                            source_id: area.source_id,
                        });
                    }
                }
            } else {
                flushed.push(area);
            }
        }
        self.dirty_areas_update_time = 0.0;
        flushed
    }

    /// Clear all accumulated dirty regions and reset timer.
    pub fn reset(&mut self) {
        self.dirty_areas.clear();
        self.dirty_areas_update_time = 0.0;
    }
}

/// Compute the intersection box of two valid FNavBox values, or `None` if disjoint.
fn overlap_boxes(a: &FNavBox, b: &FNavBox) -> Option<FNavBox> {
    if !a.intersects(b) {
        return None;
    }
    let min = [
        a.min[0].max(b.min[0]),
        a.min[1].max(b.min[1]),
        a.min[2].max(b.min[2]),
    ];
    let max = [
        a.max[0].min(b.max[0]),
        a.max[1].min(b.max[1]),
        a.max[2].min(b.max[2]),
    ];
    Some(FNavBox::new(min, max))
}
