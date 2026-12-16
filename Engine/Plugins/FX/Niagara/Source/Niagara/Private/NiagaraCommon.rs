use hashbrown::HashMap;

use crate::niagara_component::UNiagaraComponent;

/// Revision counter table keyed by Niagara system asset identifier.
pub type FNiagaraSystemRevisionMap = HashMap<u64, u32>;

/// Runtime Niagara platform CVar configuration matching globals in `NiagaraCommon.cpp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraCommonCVars {
    pub b_allow_compute_shaders: bool,
    pub b_allow_gpu_particles: bool,
    pub b_gpu_culling: bool,
    pub max_stat_instance_reports: i32,
    pub max_stat_recorded_frames: i32,
}

impl Default for FNiagaraCommonCVars {
    /// Construct default Niagara runtime CVar flags matching UE engine defaults.
    fn default() -> Self {
        Self {
            b_allow_compute_shaders: true,
            b_allow_gpu_particles: true,
            b_gpu_culling: true,
            max_stat_instance_reports: 20,
            max_stat_recorded_frames: 30,
        }
    }
}

/// Axis-aligned bounding box computed for Niagara particles (`FNiagaraBounds`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub b_valid: bool,
}

impl Default for FNiagaraBounds {
    /// Construct an empty invalid bounding box.
    fn default() -> Self {
        Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
            b_valid: false,
        }
    }
}

impl FNiagaraBounds {
    /// Compute a padded AABB enclosing `positions` with optional per-axis half-extent `padding`.
    pub fn from_positions(positions: &[[f32; 3]], padding: [f32; 3]) -> Self {
        if positions.is_empty() {
            return Self::default();
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in positions {
            for c in 0..3 {
                min[c] = min[c].min(p[c]);
                max[c] = max[c].max(p[c]);
            }
        }
        for c in 0..3 {
            let pad = padding[c].max(0.0);
            min[c] -= pad;
            max[c] += pad;
        }
        Self {
            min,
            max,
            b_valid: true,
        }
    }

    /// Return box center `(min + max) * 0.5`.
    pub fn center(&self) -> [f32; 3] {
        if !self.b_valid {
            return [0.0; 3];
        }
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        ]
    }

    /// Return box half-extents `(max - min) * 0.5`.
    pub fn extents(&self) -> [f32; 3] {
        if !self.b_valid {
            return [0.0; 3];
        }
        [
            0.5 * (self.max[0] - self.min[0]),
            0.5 * (self.max[1] - self.min[1]),
            0.5 * (self.max[2] - self.min[2]),
        ]
    }
}

/// Summary of actions applied by `FNiagaraSystemUpdateContext::commit_update`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraUpdateContextSummary {
    pub revisions_incremented: usize,
    pub components_destroyed_instance: usize,
    pub components_reinitialized: usize,
    pub components_reset: usize,
}

/// Batched system-edit invalidation context matching UE `FNiagaraSystemUpdateContext`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSystemUpdateContext {
    systems_to_increment_revision: Vec<u64>,
    components_to_destroy_instance: Vec<usize>,
    components_to_reinit: Vec<usize>,
    components_to_reset: Vec<usize>,
    pub b_destroy_on_add: bool,
    pub b_only_active: bool,
    pub b_revision_search_skipped: bool,
}

impl FNiagaraSystemUpdateContext {
    /// Construct an update context specifying whether added components destroy or reset.
    pub fn new(b_destroy_on_add: bool, b_only_active: bool) -> Self {
        Self {
            b_destroy_on_add,
            b_only_active,
            ..Self::default()
        }
    }

    /// Queue a system asset ID to receive a revision bump on commit.
    pub fn add_system_revision_bump(&mut self, system_id: u64) {
        if !self.systems_to_increment_revision.contains(&system_id) {
            self.systems_to_increment_revision.push(system_id);
        }
    }

    /// Queue component slot `idx` for instance destruction before recache.
    pub fn add_component_to_destroy_instance(&mut self, idx: usize) {
        if !self.components_to_destroy_instance.contains(&idx) {
            self.components_to_destroy_instance.push(idx);
        }
    }

    /// Queue component slot `idx` for full reinitialization after recache.
    pub fn add_component_to_reinit(&mut self, idx: usize) {
        if !self.components_to_reinit.contains(&idx) {
            self.components_to_reinit.push(idx);
        }
    }

    /// Queue component slot `idx` for simulation reset on commit.
    pub fn add_component_to_reset(&mut self, idx: usize) {
        if !self.components_to_reset.contains(&idx) {
            self.components_to_reset.push(idx);
        }
    }

    /// Commit queued system revision increments and component resets/reinits in UE order.
    pub fn commit_update(
        &mut self,
        system_revisions: &mut HashMap<u64, u32>,
        components: &mut [UNiagaraComponent],
    ) -> FNiagaraUpdateContextSummary {
        let mut summary = FNiagaraUpdateContextSummary::default();

        for idx in self.components_to_destroy_instance.drain(..) {
            if let Some(comp) = components.get_mut(idx) {
                comp.destroy_instance();
                summary.components_destroyed_instance += 1;
            }
        }

        if self.b_revision_search_skipped {
            for rev in system_revisions.values_mut() {
                *rev = rev.wrapping_add(1);
                summary.revisions_incremented += 1;
            }
            self.systems_to_increment_revision.clear();
            self.b_revision_search_skipped = false;
        } else {
            for sys_id in self.systems_to_increment_revision.drain(..) {
                let entry = system_revisions.entry(sys_id).or_insert(0);
                *entry = entry.wrapping_add(1);
                summary.revisions_incremented += 1;
            }
        }

        for idx in self.components_to_reinit.drain(..) {
            if let Some(comp) = components.get_mut(idx)
                && (!self.b_only_active || !comp.is_complete())
            {
                comp.activate(true);
                summary.components_reinitialized += 1;
            }
        }

        for idx in self.components_to_reset.drain(..) {
            if let Some(comp) = components.get_mut(idx)
                && (!self.b_only_active || !comp.is_complete())
            {
                comp.reset_system();
                summary.components_reset += 1;
            }
        }

        summary
    }
}
