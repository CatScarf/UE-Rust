use crate::sample_track_base::{
    ESampleTrackMode, ESampleTrackType, FSampleTrackBase, FSampleTrackIndex,
};

/// Tolerance-aware equality trait matching UE 6 FSampleTrackBase::Equals specializations.
pub trait SampleTrackValue: Clone {
    /// Return the UE 6 ETrackType tag for this value type.
    fn track_type() -> ESampleTrackType;

    /// Compare two samples within the requested floating-point tolerance.
    fn approx_eq(&self, other: &Self, tolerance: f32) -> bool;
}

impl SampleTrackValue for bool {
    /// Return Bool track type.
    fn track_type() -> ESampleTrackType {
        ESampleTrackType::Bool
    }

    /// Compare booleans exactly.
    fn approx_eq(&self, other: &Self, _tolerance: f32) -> bool {
        self == other
    }
}

impl SampleTrackValue for i32 {
    /// Return Int32 track type.
    fn track_type() -> ESampleTrackType {
        ESampleTrackType::Int32
    }

    /// Compare signed integers exactly.
    fn approx_eq(&self, other: &Self, _tolerance: f32) -> bool {
        self == other
    }
}

impl SampleTrackValue for u32 {
    /// Return Uint32 track type.
    fn track_type() -> ESampleTrackType {
        ESampleTrackType::Uint32
    }

    /// Compare unsigned integers exactly.
    fn approx_eq(&self, other: &Self, _tolerance: f32) -> bool {
        self == other
    }
}

impl SampleTrackValue for f32 {
    /// Return Float track type.
    fn track_type() -> ESampleTrackType {
        ESampleTrackType::Float
    }

    /// Compare floats within `tolerance`.
    fn approx_eq(&self, other: &Self, tolerance: f32) -> bool {
        (*self - *other).abs() <= tolerance
    }
}

impl SampleTrackValue for String {
    /// Return String track type.
    fn track_type() -> ESampleTrackType {
        ESampleTrackType::String
    }

    /// Compare strings exactly.
    fn approx_eq(&self, other: &Self, _tolerance: f32) -> bool {
        self == other
    }
}

impl SampleTrackValue for [f32; 3] {
    /// Return Vector3f track type.
    fn track_type() -> ESampleTrackType {
        ESampleTrackType::Vector3f
    }

    /// Compare 3D vectors component-wise within `tolerance`.
    fn approx_eq(&self, other: &Self, tolerance: f32) -> bool {
        (0..3).all(|i| (self[i] - other[i]).abs() <= tolerance)
    }
}

impl SampleTrackValue for [f32; 4] {
    /// Return Quatf track type.
    fn track_type() -> ESampleTrackType {
        ESampleTrackType::Quatf
    }

    /// Compare quaternions accounting for double-cover sign equivalence.
    fn approx_eq(&self, other: &Self, tolerance: f32) -> bool {
        let same = (0..4).all(|i| (self[i] - other[i]).abs() <= tolerance);
        let neg = (0..4).all(|i| (self[i] + other[i]).abs() <= tolerance);
        same || neg
    }
}

/// Typed compressed sample track matching UE 6 FSampleTrack<T>.
#[derive(Debug, Default, Clone)]
pub struct FSampleTrack<T> {
    pub base: FSampleTrackBase,
    pub values: Vec<T>,
}

impl<T: SampleTrackValue> FSampleTrack<T> {
    /// Construct an empty named typed sample track.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            base: FSampleTrackBase::new(name),
            values: Vec::new(),
        }
    }

    /// Return the track's UE 6 ETrackType identifier.
    pub fn track_type(&self) -> ESampleTrackType {
        T::track_type()
    }

    /// Return the number of unique stored values.
    pub fn num_stored_values(&self) -> usize {
        self.values.len()
    }

    /// Append a new sample, deduplicating consecutive equal samples within `tolerance`.
    pub fn add_sample(&mut self, value: T, tolerance: f32) {
        if let Some(last) = self.values.last()
            && last.approx_eq(&value, tolerance)
        {
            self.base.add_time_index(true);
            return;
        }
        self.base.add_time_index(false);
        self.values.push(value);
    }

    /// Read the sample stored at `sample_index`, resolving through the atlas when active.
    pub fn value_at_sample_index(&self, sample_index: usize) -> Option<&T> {
        let idx = self.base.resolve_value_index(sample_index);
        self.values.get(idx)
    }

    /// Sample the track at container `time_index`, updating the cached lookup cursor.
    pub fn value_at_time_index(
        &self,
        time_index: i32,
        cursor: &mut FSampleTrackIndex,
    ) -> Option<T> {
        let sample_idx = self
            .base
            .get_sample_index_for_time_index(time_index, cursor)?;
        self.value_at_sample_index(sample_idx).cloned()
    }

    /// Build an atlas deduplicating repeated values across the track when memory is saved.
    pub fn add_atlas(&mut self, force: bool, tolerance: f32) -> bool {
        if self.base.uses_atlas() || self.values.len() <= 1 {
            return false;
        }
        let mut unique: Vec<T> = Vec::new();
        let mut atlas: Vec<i32> = Vec::with_capacity(self.values.len());
        for value in &self.values {
            if let Some(pos) = unique.iter().position(|u| u.approx_eq(value, tolerance)) {
                atlas.push(pos as i32);
            } else {
                atlas.push(unique.len() as i32);
                unique.push(value.clone());
            }
        }
        if !force && unique.len() >= self.values.len() {
            return false;
        }
        self.values = unique;
        self.base.atlas = atlas;
        true
    }

    /// Flatten atlas indirection back into direct per-sample values.
    pub fn remove_atlas(&mut self) -> bool {
        if !self.base.uses_atlas() {
            return false;
        }
        let mut expanded = Vec::with_capacity(self.base.atlas.len());
        for &idx in &self.base.atlas {
            if let Some(v) = self.values.get(idx.max(0) as usize) {
                expanded.push(v.clone());
            }
        }
        self.values = expanded;
        self.base.atlas.clear();
        true
    }

    /// Convert a sampled track into dense complete storage when every time index has a sample.
    pub fn convert_to_complete(&mut self, force: bool) -> bool {
        if self.base.mode != ESampleTrackMode::Sampled {
            return false;
        }
        let num_times = self.base.num_times_in_container.max(0) as usize;
        if !force && self.base.time_indices.len() < num_times {
            return false;
        }
        let mut cursor = FSampleTrackIndex::make_singleton();
        let mut dense = Vec::with_capacity(num_times);
        for t in 0..num_times {
            if let Some(v) = self.value_at_time_index(t as i32, &mut cursor) {
                dense.push(v);
            }
        }
        self.values = dense;
        self.base.atlas.clear();
        self.base.time_indices.clear();
        self.base.mode = ESampleTrackMode::Complete;
        true
    }

    /// Compare two typed tracks across all samples within `tolerance`.
    pub fn is_identical(&self, other: &Self, tolerance: f32) -> bool {
        if self.base.mode != other.base.mode
            || self.base.num_times_in_container != other.base.num_times_in_container
            || self.base.num_samples() != other.base.num_samples()
        {
            return false;
        }
        for i in 0..self.base.num_samples() {
            match (
                self.value_at_sample_index(i),
                other.value_at_sample_index(i),
            ) {
                (Some(a), Some(b)) if a.approx_eq(b, tolerance) => {}
                _ => return false,
            }
        }
        true
    }

    /// Reset all samples and base metadata.
    pub fn reset(&mut self) {
        self.base.reset();
        self.values.clear();
    }
}
