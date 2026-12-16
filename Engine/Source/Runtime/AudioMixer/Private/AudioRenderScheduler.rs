use crate::bus::FAudioBusKey;
use crate::render_step::IAudioMixerRenderStep;
use hashbrown::HashMap;
use smallvec::SmallVec;
use std::sync::{Arc, Mutex};

/// Shared handle to an executable render step.
pub type FAudioRenderStepPtr = Arc<Mutex<dyn IAudioMixerRenderStep + Send>>;

/// Identifier that uniquely distinguishes a render step in `FAudioRenderScheduler`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FAudioRenderStepId(u64);

impl FAudioRenderStepId {
    pub const INVALID: Self = Self(u64::MAX);

    /// Construct a step identifier from a wave instance play order.
    pub fn from_wave_instance_play_order(play_order: u32) -> Self {
        Self((play_order as u64) | (1_u64 << 63))
    }

    /// Construct a step identifier from an audio bus key.
    pub fn from_audio_bus_key(bus_key: FAudioBusKey) -> Self {
        let instance_hi = (bus_key.instance_id.wrapping_add(1) as u64) << 32;
        Self(instance_hi | (bus_key.object_id as u64))
    }

    /// Return the encoded integer identifier value.
    pub fn get_raw_value(&self) -> u64 {
        self.0
    }

    /// Whether the identifier is valid.
    pub fn is_valid(&self) -> bool {
        *self != Self::INVALID
    }
}

impl Default for FAudioRenderStepId {
    /// Default to the invalid step identifier.
    fn default() -> Self {
        Self::INVALID
    }
}

#[derive(Default)]
struct FStepEntry {
    step_id: FAudioRenderStepId,
    step_interface: Option<FAudioRenderStepPtr>,
    prerequisites: SmallVec<[usize; 4]>,
    reference_count: i32,
    b_launched: bool,
    b_check_broken_links: bool,
    next_free_index: Option<usize>,
}

/// Schedules audio render work items with dependency ordering and cycle breaking.
#[derive(Default)]
pub struct FAudioRenderScheduler {
    index_map: HashMap<FAudioRenderStepId, usize>,
    steps: Vec<FStepEntry>,
    first_free_index: Option<usize>,
    active_steps: Vec<usize>,
    b_dirty: bool,
    broken_links: Vec<(usize, usize)>,
}

impl FAudioRenderScheduler {
    /// Create an empty render scheduler.
    pub fn new() -> Self {
        Self {
            index_map: HashMap::new(),
            steps: Vec::new(),
            first_free_index: None,
            active_steps: Vec::new(),
            b_dirty: true,
            broken_links: Vec::new(),
        }
    }

    /// Add a render step with the given identifier, ignoring duplicates.
    pub fn add_step(&mut self, id: FAudioRenderStepId, step: FAudioRenderStepPtr) -> bool {
        if !id.is_valid() {
            return false;
        }
        let index = self.get_internal_index(id);
        let entry = &mut self.steps[index];
        if entry.step_interface.is_some() {
            return false;
        }
        entry.step_interface = Some(step);
        entry.reference_count += 1;
        self.b_dirty = true;
        true
    }

    /// Remove a previously added render step by identifier.
    pub fn remove_step(&mut self, id: FAudioRenderStepId) -> bool {
        if !id.is_valid() {
            return false;
        }
        let Some(&index) = self.index_map.get(&id) else {
            return false;
        };
        if self.steps[index].step_interface.is_none() {
            return false;
        }
        self.steps[index].step_interface = None;
        self.remove_reference(index);
        self.b_dirty = true;
        true
    }

    /// Declare that `second_step` depends on `first_step` executing first.
    pub fn add_dependency(
        &mut self,
        first_step: FAudioRenderStepId,
        second_step: FAudioRenderStepId,
    ) {
        if !first_step.is_valid() || !second_step.is_valid() || first_step == second_step {
            return;
        }
        let first_index = self.get_internal_index(first_step);
        let second_index = self.get_internal_index(second_step);
        self.steps[second_index].prerequisites.push(first_index);
        self.steps[second_index].reference_count += 1;
        self.steps[first_index].reference_count += 1;
        self.b_dirty = true;
    }

    /// Remove one dependency edge added by `add_dependency`.
    pub fn remove_dependency(
        &mut self,
        first_step: FAudioRenderStepId,
        second_step: FAudioRenderStepId,
    ) -> bool {
        if !first_step.is_valid() || !second_step.is_valid() || first_step == second_step {
            return false;
        }
        let (Some(&first_index), Some(&second_index)) = (
            self.index_map.get(&first_step),
            self.index_map.get(&second_step),
        ) else {
            return false;
        };
        let pos = self.steps[second_index]
            .prerequisites
            .iter()
            .position(|&idx| idx == first_index);
        if let Some(pos) = pos {
            self.steps[second_index].prerequisites.swap_remove(pos);
            self.remove_reference(first_index);
            self.remove_reference(second_index);
            self.b_dirty = true;
            return true;
        }
        self.b_dirty = true;
        false
    }

    /// Execute all active steps in dependency order for one render block.
    pub fn render_block(&mut self, b_single_threaded: bool) {
        self.schedule_all(b_single_threaded);
    }

    /// Return the step identifiers in the current scheduled order.
    pub fn get_ordered_step_ids(&self) -> Vec<FAudioRenderStepId> {
        self.active_steps
            .iter()
            .filter_map(|&idx| self.steps.get(idx).map(|entry| entry.step_id))
            .collect()
    }

    /// Return the number of retained broken links used to break cycles deterministically.
    pub fn get_broken_link_count(&self) -> usize {
        self.broken_links.len()
    }

    /// Return the number of currently active step slots (including placeholder prerequisites).
    pub fn get_active_step_count(&self) -> usize {
        self.active_steps.len()
    }

    /// Map an external step identifier onto an internal slot index, reusing freed slots.
    fn get_internal_index(&mut self, id: FAudioRenderStepId) -> usize {
        if let Some(&existing) = self.index_map.get(&id) {
            return existing;
        }
        let index = if let Some(free) = self.first_free_index {
            self.first_free_index = self.steps[free].next_free_index;
            self.steps[free].next_free_index = None;
            free
        } else {
            self.steps.push(FStepEntry::default());
            self.steps.len() - 1
        };
        self.steps[index].step_id = id;
        self.index_map.insert(id, index);
        self.active_steps.push(index);
        index
    }

    /// Decrement a step entry reference count and recycle the slot when unreferenced.
    fn remove_reference(&mut self, index: usize) {
        if self.steps[index].reference_count <= 0 {
            return;
        }
        self.steps[index].reference_count -= 1;
        if self.steps[index].reference_count == 0 {
            let step_id = self.steps[index].step_id;
            self.index_map.remove(&step_id);
            if let Some(pos) = self.active_steps.iter().position(|&idx| idx == index) {
                self.active_steps.remove(pos);
            }
            self.steps[index] = FStepEntry {
                next_free_index: self.first_free_index,
                ..FStepEntry::default()
            };
            self.first_free_index = Some(index);
        }
    }

    /// Schedule and execute every active step, breaking cycles if stalled.
    fn schedule_all(&mut self, b_single_threaded: bool) {
        let mut ordered_steps = Vec::with_capacity(self.active_steps.len());
        let mut first_pending_step_index = 0usize;
        self.check_broken_links();

        while ordered_steps.len() < self.active_steps.len() {
            let ready = self.collect_ready_wave(&mut first_pending_step_index);
            if ready.is_empty() {
                self.break_cycle(first_pending_step_index);
                continue;
            }
            self.execute_wave(
                &ready,
                b_single_threaded,
                &mut ordered_steps,
                &mut first_pending_step_index,
            );
        }

        for &(first_step, second_step) in &self.broken_links {
            self.steps[second_step].prerequisites.push(first_step);
        }
        for entry in &mut self.steps {
            entry.b_launched = false;
            entry.b_check_broken_links = false;
        }
        self.active_steps = ordered_steps;
        self.b_dirty = false;
    }

    /// Collect all pending steps whose prerequisites are satisfied in this pass.
    fn collect_ready_wave(&self, first_pending_step_index: &mut usize) -> Vec<usize> {
        let mut ready = Vec::new();
        for pos in *first_pending_step_index..self.active_steps.len() {
            let step_index = self.active_steps[pos];
            let entry = &self.steps[step_index];
            if entry.b_launched {
                if pos == *first_pending_step_index {
                    *first_pending_step_index += 1;
                }
                continue;
            }
            let can_launch = !self.b_dirty
                || entry
                    .prerequisites
                    .iter()
                    .all(|&prereq| self.steps[prereq].b_launched);
            if can_launch {
                ready.push(step_index);
            }
        }
        ready
    }

    /// Run a ready wave of steps and mark them launched in topological order.
    fn execute_wave(
        &mut self,
        ready: &[usize],
        b_single_threaded: bool,
        ordered_steps: &mut Vec<usize>,
        first_pending_step_index: &mut usize,
    ) {
        if b_single_threaded || ready.len() <= 1 || self.any_broken_link_in_wave(ready) {
            for &step_index in ready {
                if let Some(step) = self.steps[step_index].step_interface.as_ref() {
                    let mut guard = step.lock().unwrap_or_else(|p| p.into_inner());
                    guard.do_render_step();
                }
            }
        } else {
            let interfaces: Vec<FAudioRenderStepPtr> = ready
                .iter()
                .filter_map(|&idx| self.steps[idx].step_interface.as_ref().map(Arc::clone))
                .collect();
            std::thread::scope(|scope| {
                for step in &interfaces {
                    let step = Arc::clone(step);
                    scope.spawn(move || {
                        let mut guard = step.lock().unwrap_or_else(|p| p.into_inner());
                        guard.do_render_step();
                    });
                }
            });
        }

        for &step_index in ready {
            self.steps[step_index].b_launched = true;
            ordered_steps.push(step_index);
            if self.active_steps.get(*first_pending_step_index) == Some(&step_index) {
                *first_pending_step_index += 1;
            }
        }
    }

    /// Return whether any step in `ready` participates in a broken cycle link.
    fn any_broken_link_in_wave(&self, ready: &[usize]) -> bool {
        ready
            .iter()
            .any(|&idx| self.steps[idx].b_check_broken_links)
    }

    /// Follow pending prerequisites from the first stalled step until detecting and breaking a cycle.
    fn break_cycle(&mut self, first_pending_step_index: usize) {
        let mut current_step = self.active_steps[first_pending_step_index];
        let mut visited_indices = vec![current_step];
        loop {
            let prereq_step = self.steps[current_step]
                .prerequisites
                .iter()
                .copied()
                .find(|&prereq| !self.steps[prereq].b_launched);
            let Some(prereq_step) = prereq_step else {
                break;
            };
            if visited_indices.contains(&prereq_step) {
                self.break_link(prereq_step, current_step);
                self.broken_links.push((prereq_step, current_step));
                return;
            }
            current_step = prereq_step;
            visited_indices.push(current_step);
        }
    }

    /// Re-break still-active cyclic links and prune links that no longer form a cycle.
    fn check_broken_links(&mut self) {
        let mut index = 0usize;
        while index < self.broken_links.len() {
            let (first, second) = self.broken_links[index];
            let still_cyclic = !self.b_dirty
                || (self.steps[second].prerequisites.contains(&first)
                    && self.find_indirect_link(second, first));
            if still_cyclic {
                self.break_link(first, second);
                index += 1;
            } else {
                self.broken_links.swap_remove(index);
            }
        }
    }

    /// Remove `first_step` from `second_step` prerequisites and flag both endpoints for cycle safety.
    fn break_link(&mut self, first_step: usize, second_step: usize) {
        if let Some(pos) = self.steps[second_step]
            .prerequisites
            .iter()
            .position(|&idx| idx == first_step)
        {
            self.steps[second_step].prerequisites.swap_remove(pos);
        }
        self.steps[first_step].b_check_broken_links = true;
        self.steps[second_step].b_check_broken_links = true;
    }

    /// Determine whether `first_step` can be reached through prerequisites of `second_step`.
    fn find_indirect_link(&self, first_step: usize, second_step: usize) -> bool {
        let mut skipped = Vec::new();
        self.find_indirect_link_skipping(first_step, second_step, &mut skipped)
    }

    /// Recursive depth-first reachability test avoiding already-visited vertices.
    fn find_indirect_link_skipping(
        &self,
        first_step: usize,
        second_step: usize,
        steps_to_skip: &mut Vec<usize>,
    ) -> bool {
        steps_to_skip.push(second_step);
        for &prereq in &self.steps[second_step].prerequisites {
            if prereq == first_step {
                return true;
            }
            if steps_to_skip.contains(&prereq) {
                continue;
            }
            if self.find_indirect_link_skipping(first_step, prereq, steps_to_skip) {
                return true;
            }
        }
        false
    }
}
