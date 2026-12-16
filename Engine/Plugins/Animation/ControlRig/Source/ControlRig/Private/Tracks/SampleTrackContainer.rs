use crate::composed_sample_track::FComposedTransformSampleTrack;
use crate::sample_track::FSampleTrack;
use crate::sample_track_base::{ESampleTrackType, FSampleTrackIndex};
use std::collections::BTreeMap;

/// Static enum dispatch over concrete sample track types held by FSampleTrackContainer.
#[derive(Debug, Clone)]
pub enum FSampleTrackEntry {
    Bool(FSampleTrack<bool>),
    Int32(FSampleTrack<i32>),
    Uint32(FSampleTrack<u32>),
    Float(FSampleTrack<f32>),
    String(FSampleTrack<String>),
    Vector3f(FSampleTrack<[f32; 3]>),
    Quatf(FSampleTrack<[f32; 4]>),
    Transform(Box<FComposedTransformSampleTrack>),
}

impl FSampleTrackEntry {
    /// Return the primary track name.
    pub fn name(&self) -> &str {
        match self {
            Self::Bool(t) => t.base.name(),
            Self::Int32(t) => t.base.name(),
            Self::Uint32(t) => t.base.name(),
            Self::Float(t) => t.base.name(),
            Self::String(t) => t.base.name(),
            Self::Vector3f(t) => t.base.name(),
            Self::Quatf(t) => t.base.name(),
            Self::Transform(t) => &t.name,
        }
    }

    /// Return the UE 6 ETrackType of this entry.
    pub fn track_type(&self) -> ESampleTrackType {
        match self {
            Self::Bool(_) => ESampleTrackType::Bool,
            Self::Int32(_) => ESampleTrackType::Int32,
            Self::Uint32(_) => ESampleTrackType::Uint32,
            Self::Float(_) => ESampleTrackType::Float,
            Self::String(_) => ESampleTrackType::String,
            Self::Vector3f(_) => ESampleTrackType::Vector3f,
            Self::Quatf(_) => ESampleTrackType::Quatf,
            Self::Transform(_) => ESampleTrackType::Transformf,
        }
    }

    /// Compact repeated values into an atlas on this track.
    pub fn compact_atlas(&mut self, tolerance: f32) {
        match self {
            Self::Bool(t) => {
                t.add_atlas(false, tolerance);
            }
            Self::Int32(t) => {
                t.add_atlas(false, tolerance);
            }
            Self::Uint32(t) => {
                t.add_atlas(false, tolerance);
            }
            Self::Float(t) => {
                t.add_atlas(false, tolerance);
            }
            Self::String(t) => {
                t.add_atlas(false, tolerance);
            }
            Self::Vector3f(t) => {
                t.add_atlas(false, tolerance);
            }
            Self::Quatf(t) => {
                t.add_atlas(false, tolerance);
            }
            Self::Transform(t) => {
                t.location_track.add_atlas(false, tolerance);
                t.rotation_track.add_atlas(false, tolerance);
                t.scale_track.add_atlas(false, tolerance);
            }
        }
    }
}

/// Container storing synchronized timeline tracks matching UE 6 FSampleTrackContainer.
#[derive(Debug, Default, Clone)]
pub struct FSampleTrackContainer {
    pub force_compression: bool,
    absolute_times: FSampleTrack<f32>,
    delta_times: FSampleTrack<f32>,
    tracks: Vec<FSampleTrackEntry>,
    name_to_index: BTreeMap<String, usize>,
}

impl FSampleTrackContainer {
    pub const ABSOLUTE_TIME_NAME: &'static str = "AbsoluteTime";
    pub const DELTA_TIME_NAME: &'static str = "DeltaTime";

    /// Construct an empty track container with initialized time tracks.
    pub fn new() -> Self {
        Self {
            force_compression: false,
            absolute_times: FSampleTrack::new(Self::ABSOLUTE_TIME_NAME),
            delta_times: FSampleTrack::new(Self::DELTA_TIME_NAME),
            tracks: Vec::new(),
            name_to_index: BTreeMap::new(),
        }
    }

    /// Clear all tracks and time samples.
    pub fn reset(&mut self) {
        self.absolute_times.reset();
        self.delta_times.reset();
        self.tracks.clear();
        self.name_to_index.clear();
    }

    /// Run atlas compaction across all stored tracks.
    pub fn compact(&mut self, tolerance: f32) {
        for track in &mut self.tracks {
            track.compact_atlas(tolerance);
        }
        self.rebuild_name_map();
    }

    /// Append an absolute time and delta time sample and return its time index.
    pub fn add_time_sample(&mut self, absolute_time: f32, delta_time: f32) -> i32 {
        self.absolute_times.add_sample(absolute_time, 1.0e-4);
        self.delta_times.add_sample(delta_time, 1.0e-4);
        self.num_times() - 1
    }

    /// Append a new frame from `delta_time` accumulating onto the last absolute time.
    pub fn add_time_sample_from_delta_time(&mut self, delta_time: f32) -> i32 {
        let next_abs = if self.num_times() == 0 {
            0.0
        } else {
            self.last_absolute_time() + delta_time
        };
        self.add_time_sample(next_abs, delta_time)
    }

    /// Return the total number of recorded timeline samples.
    pub fn num_times(&self) -> i32 {
        self.absolute_times.base.num_times_in_container
    }

    /// Return the `[start, end]` absolute time range across recorded frames.
    pub fn time_range(&self) -> [f32; 2] {
        let n = self.num_times();
        if n <= 0 {
            return [0.0, 0.0];
        }
        [self.absolute_time(0), self.absolute_time(n - 1)]
    }

    /// Return the absolute time at `time_index`.
    pub fn absolute_time(&self, time_index: i32) -> f32 {
        let mut cursor = FSampleTrackIndex::make_singleton();
        self.absolute_times
            .value_at_time_index(time_index, &mut cursor)
            .unwrap_or(0.0)
    }

    /// Return the delta time at `time_index`.
    pub fn delta_time(&self, time_index: i32) -> f32 {
        let mut cursor = FSampleTrackIndex::make_singleton();
        self.delta_times
            .value_at_time_index(time_index, &mut cursor)
            .unwrap_or(0.0)
    }

    /// Return the last recorded absolute time.
    pub fn last_absolute_time(&self) -> f32 {
        let n = self.num_times();
        if n <= 0 {
            0.0
        } else {
            self.absolute_time(n - 1)
        }
    }

    /// Return the last recorded delta time.
    pub fn last_delta_time(&self) -> f32 {
        let n = self.num_times();
        if n <= 0 { 0.0 } else { self.delta_time(n - 1) }
    }

    /// Locate the greatest time index whose absolute time is `<= target_time`.
    pub fn time_index_for_absolute_time(&self, target_time: f32) -> i32 {
        let n = self.num_times();
        if n <= 0 {
            return -1;
        }
        let mut best = 0;
        for i in 0..n {
            if self.absolute_time(i) <= target_time {
                best = i;
            } else {
                break;
            }
        }
        best
    }

    /// Insert a named track and return its index inside the container.
    pub fn add_track(&mut self, mut entry: FSampleTrackEntry) -> usize {
        let idx = self.tracks.len();
        match &mut entry {
            FSampleTrackEntry::Bool(t) => t.base.track_index = idx as i32,
            FSampleTrackEntry::Int32(t) => t.base.track_index = idx as i32,
            FSampleTrackEntry::Uint32(t) => t.base.track_index = idx as i32,
            FSampleTrackEntry::Float(t) => t.base.track_index = idx as i32,
            FSampleTrackEntry::String(t) => t.base.track_index = idx as i32,
            FSampleTrackEntry::Vector3f(t) => t.base.track_index = idx as i32,
            FSampleTrackEntry::Quatf(t) => t.base.track_index = idx as i32,
            FSampleTrackEntry::Transform(t) => {
                t.location_track.base.track_index = idx as i32;
                t.rotation_track.base.track_index = idx as i32;
                t.scale_track.base.track_index = idx as i32;
            }
        }
        self.name_to_index
            .insert(entry.name().to_ascii_lowercase(), idx);
        self.tracks.push(entry);
        idx
    }

    /// Return the number of user tracks stored in the container.
    pub fn num_tracks(&self) -> usize {
        self.tracks.len()
    }

    /// Look up a track index by case-insensitive name.
    pub fn track_index(&self, name: &str) -> Option<usize> {
        self.name_to_index.get(&name.to_ascii_lowercase()).copied()
    }

    /// Borrow a track by index.
    pub fn track(&self, index: usize) -> Option<&FSampleTrackEntry> {
        self.tracks.get(index)
    }

    /// Mutably borrow a track by index.
    pub fn track_mut(&mut self, index: usize) -> Option<&mut FSampleTrackEntry> {
        self.tracks.get_mut(index)
    }

    /// Rebuild the case-insensitive name-to-index lookup table.
    fn rebuild_name_map(&mut self) {
        self.name_to_index.clear();
        for (idx, track) in self.tracks.iter().enumerate() {
            self.name_to_index
                .insert(track.name().to_ascii_lowercase(), idx);
        }
    }
}

/// Wrapper struct owning an FSampleTrackContainer matching UE 6 FSampleTrackHost.
#[derive(Debug, Default, Clone)]
pub struct FSampleTrackHost {
    pub container: FSampleTrackContainer,
}

impl FSampleTrackHost {
    /// Construct a host with a fresh sample track container.
    pub fn new() -> Self {
        Self {
            container: FSampleTrackContainer::new(),
        }
    }

    /// Reset all tracks and timeline samples.
    pub fn reset(&mut self) {
        self.container.reset();
    }

    /// Compact all tracks using UE 6's default tolerance.
    pub fn compact(&mut self) {
        self.container.compact(1.0e-4);
    }
}
