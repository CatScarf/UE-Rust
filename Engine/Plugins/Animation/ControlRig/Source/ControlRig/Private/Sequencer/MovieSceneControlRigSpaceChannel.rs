use crate::rig_hierarchy_defines::FRigElementKey;

/// Space switching target domain matching UE 6 EMovieSceneControlRigSpaceType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneControlRigSpaceType {
    #[default]
    Parent = 0,
    World = 1,
    ControlRig = 2,
}

/// Space keyframe value matching UE 6 FMovieSceneControlRigSpaceBaseKey.
#[derive(Debug, Default, Clone, Eq)]
pub struct FMovieSceneControlRigSpaceBaseKey {
    pub space_type: EMovieSceneControlRigSpaceType,
    pub control_rig_element: FRigElementKey,
}

impl std::hash::Hash for FMovieSceneControlRigSpaceBaseKey {
    /// Hash space type and (for ControlRig spaces) the referenced element key.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.space_type.hash(state);
        if self.space_type == EMovieSceneControlRigSpaceType::ControlRig {
            self.control_rig_element.hash(state);
        }
    }
}

impl PartialEq for FMovieSceneControlRigSpaceBaseKey {
    /// Compare space keys matching UE 6 operator== (element only compared for ControlRig space).
    fn eq(&self, other: &Self) -> bool {
        self.space_type == other.space_type
            && (self.space_type != EMovieSceneControlRigSpaceType::ControlRig
                || self.control_rig_element == other.control_rig_element)
    }
}

impl FMovieSceneControlRigSpaceBaseKey {
    /// Return the human-readable space name matching UE 6 GetName.
    pub fn name(&self) -> String {
        match self.space_type {
            EMovieSceneControlRigSpaceType::Parent => "Parent".to_string(),
            EMovieSceneControlRigSpaceType::World => "World".to_string(),
            EMovieSceneControlRigSpaceType::ControlRig => self.control_rig_element.name.clone(),
        }
    }
}

/// Half-open frame interval during which a single space key applies matching UE 6 FSpaceRange.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSpaceRange {
    pub start_frame: i32,
    pub end_frame: i32,
    pub key: FMovieSceneControlRigSpaceBaseKey,
}

/// Stepped curve of space-switch keyframes matching UE 6 FMovieSceneControlRigSpaceChannel.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneControlRigSpaceChannel {
    pub key_times: Vec<i32>,
    pub key_values: Vec<FMovieSceneControlRigSpaceBaseKey>,
    pub default_value: Option<FMovieSceneControlRigSpaceBaseKey>,
}

impl FMovieSceneControlRigSpaceChannel {
    /// Return the number of keyframes stored in this channel.
    pub fn num_keys(&self) -> usize {
        self.key_times.len()
    }

    /// Remove all keyframes and clear the default value.
    pub fn reset(&mut self) {
        self.key_times.clear();
        self.key_values.clear();
        self.default_value = None;
    }

    /// Insert or replace a keyframe at `frame_number`, maintaining sorted order.
    pub fn add_key(
        &mut self,
        frame_number: i32,
        value: FMovieSceneControlRigSpaceBaseKey,
    ) -> usize {
        match self.key_times.binary_search(&frame_number) {
            Ok(idx) => {
                self.key_values[idx] = value;
                idx
            }
            Err(idx) => {
                self.key_times.insert(idx, frame_number);
                self.key_values.insert(idx, value);
                idx
            }
        }
    }

    /// Delete keys strictly before or at/after `frame_number`.
    pub fn delete_keys_from(&mut self, frame_number: i32, delete_before: bool) {
        let mut new_times = Vec::with_capacity(self.key_times.len());
        let mut new_vals = Vec::with_capacity(self.key_values.len());
        for (&t, v) in self.key_times.iter().zip(self.key_values.iter()) {
            let remove = if delete_before {
                t < frame_number
            } else {
                t >= frame_number
            };
            if !remove {
                new_times.push(t);
                new_vals.push(v.clone());
            }
        }
        self.key_times = new_times;
        self.key_values = new_vals;
    }

    /// Shift all keyframe times by `delta_frames`.
    pub fn offset(&mut self, delta_frames: i32) {
        for t in &mut self.key_times {
            *t = t.saturating_add(delta_frames);
        }
    }

    /// Evaluate the active space key at `frame_number` using stepped-constant semantics.
    pub fn evaluate(&self, frame_number: i32) -> Option<FMovieSceneControlRigSpaceBaseKey> {
        if self.key_times.is_empty() {
            return self.default_value.clone();
        }
        match self.key_times.binary_search(&frame_number) {
            Ok(idx) => self.key_values.get(idx).cloned(),
            Err(0) => self.key_values.first().cloned(),
            Err(idx) => self.key_values.get(idx - 1).cloned(),
        }
    }

    /// Return the inclusive `[min, max]` keyframe range, if any keys exist.
    pub fn compute_effective_range(&self) -> Option<(i32, i32)> {
        let first = *self.key_times.first()?;
        let last = *self.key_times.last()?;
        Some((first, last))
    }

    /// Collect all unique ControlRig element keys referenced by this channel.
    pub fn unique_space_list(&self) -> Vec<FRigElementKey> {
        let mut out = Vec::new();
        for val in &self.key_values {
            if val.space_type == EMovieSceneControlRigSpaceType::ControlRig
                && !out.contains(&val.control_rig_element)
            {
                out.push(val.control_rig_element.clone());
            }
        }
        out
    }

    /// Partition the timeline into contiguous space intervals matching UE 6 FindSpaceIntervals.
    pub fn find_space_intervals(&self) -> Vec<FSpaceRange> {
        let mut ranges = Vec::with_capacity(self.key_times.len());
        for (i, (&start, val)) in self
            .key_times
            .iter()
            .zip(self.key_values.iter())
            .enumerate()
        {
            let end = self.key_times.get(i + 1).copied().unwrap_or(i32::MAX);
            ranges.push(FSpaceRange {
                start_frame: start,
                end_frame: end,
                key: val.clone(),
            });
        }
        ranges
    }

    /// Set the fallback default space value used when no keys exist.
    pub fn set_default(&mut self, value: FMovieSceneControlRigSpaceBaseKey) {
        self.default_value = Some(value);
    }

    /// Clear any configured default space value.
    pub fn clear_default(&mut self) {
        self.default_value = None;
    }
}
