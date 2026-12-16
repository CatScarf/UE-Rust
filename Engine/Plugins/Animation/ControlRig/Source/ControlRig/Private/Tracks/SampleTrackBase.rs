/// Per-track cached sample cursor matching UE 6 FSampleTrackIndex.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSampleTrackIndex {
    samples: Vec<i32>,
    is_singleton: bool,
}

impl FSampleTrackIndex {
    /// Construct a cursor pre-sized for `num_tracks` tracks.
    pub fn with_tracks(num_tracks: usize) -> Self {
        Self {
            samples: vec![0; num_tracks],
            is_singleton: false,
        }
    }

    /// Construct a single-entry cursor for standalone track lookups.
    pub fn make_singleton() -> Self {
        Self {
            samples: vec![0],
            is_singleton: true,
        }
    }

    /// Ensure the cursor stores at least `num_tracks` sample slots.
    pub fn allocate(&mut self, num_tracks: usize) {
        if self.samples.len() < num_tracks {
            self.samples.resize(num_tracks, 0);
        }
    }

    /// Return a mutable reference to the cached sample index for `track_index`.
    pub fn sample_mut(&mut self, track_index: i32) -> &mut i32 {
        if self.is_singleton {
            if self.samples.is_empty() {
                self.samples.push(0);
            }
            return &mut self.samples[0];
        }
        let idx = track_index.max(0) as usize;
        self.allocate(idx + 1);
        &mut self.samples[idx]
    }
}

/// Stored value type identifier matching UE 6 FSampleTrackBase::ETrackType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ESampleTrackType {
    #[default]
    Unknown = 0,
    Bool,
    Int32,
    Uint32,
    Float,
    Name,
    String,
    Vector3f,
    Quatf,
    Transformf,
    LinearColor,
    ElementKey,
    ComponentKey,
    Struct,
    BoolArray,
    Int32Array,
    Uint32Array,
    FloatArray,
    NameArray,
    StringArray,
    Vector3fArray,
    QuatfArray,
    TransformfArray,
    LinearColorArray,
    ElementKeyArray,
    ComponentKeyArray,
    StructArray,
}

/// Compression and time-indexing mode matching UE 6 FSampleTrackBase::EMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ESampleTrackMode {
    #[default]
    Invalid = 0,
    Singleton,
    Sampled,
    Complete,
    Raw,
}

/// Base metadata, time-index lookup, and atlas indirection matching UE 6 FSampleTrackBase.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSampleTrackBase {
    pub names: Vec<String>,
    pub track_index: i32,
    pub referenced_track_index: Option<usize>,
    pub script_struct_name: Option<String>,
    pub mode: ESampleTrackMode,
    pub num_times_in_container: i32,
    pub time_indices: Vec<i32>,
    pub atlas: Vec<i32>,
    pub child_track_indices: Vec<usize>,
}

impl FSampleTrackBase {
    /// Construct a named base track metadata header.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            names: vec![name.into()],
            track_index: -1,
            referenced_track_index: None,
            script_struct_name: None,
            mode: ESampleTrackMode::Invalid,
            num_times_in_container: 0,
            time_indices: Vec::new(),
            atlas: Vec::new(),
            child_track_indices: Vec::new(),
        }
    }

    /// Return true when the track stores valid samples.
    pub fn is_valid(&self) -> bool {
        self.mode != ESampleTrackMode::Invalid
    }

    /// Return the primary track name, or empty string if unnamed.
    pub fn name(&self) -> &str {
        self.names.first().map_or("", String::as_str)
    }

    /// Return the number of sample entries addressed by this track.
    pub fn num_samples(&self) -> usize {
        match self.mode {
            ESampleTrackMode::Singleton => 1,
            ESampleTrackMode::Sampled => self.time_indices.len(),
            ESampleTrackMode::Complete => self.num_times_in_container.max(0) as usize,
            ESampleTrackMode::Raw | ESampleTrackMode::Invalid => 0,
        }
    }

    /// Resolve a container time index into a track sample index using cached cursor search.
    pub fn get_sample_index_for_time_index(
        &self,
        time_index: i32,
        cursor: &mut FSampleTrackIndex,
    ) -> Option<usize> {
        let clamped_time = time_index.clamp(0, (self.num_times_in_container - 1).max(0));
        let sample_slot = cursor.sample_mut(self.track_index);
        match self.mode {
            ESampleTrackMode::Singleton => {
                *sample_slot = 0;
                Some(0)
            }
            ESampleTrackMode::Sampled => {
                if self.time_indices.is_empty() {
                    return None;
                }
                let max_idx = (self.time_indices.len() - 1) as i32;
                let mut idx = (*sample_slot).clamp(0, max_idx) as usize;
                while idx > 0 && self.time_indices[idx] > clamped_time {
                    idx -= 1;
                }
                while idx + 1 < self.time_indices.len()
                    && self.time_indices[idx + 1] <= clamped_time
                {
                    idx += 1;
                }
                *sample_slot = idx as i32;
                Some(idx)
            }
            ESampleTrackMode::Complete => {
                *sample_slot = clamped_time;
                Some(clamped_time as usize)
            }
            ESampleTrackMode::Invalid | ESampleTrackMode::Raw => None,
        }
    }

    /// Return true if this track explicitly stores a sample at `time_index`.
    pub fn stores_value_for_time_index(&self, time_index: i32) -> bool {
        match self.mode {
            ESampleTrackMode::Singleton => time_index == 0,
            ESampleTrackMode::Sampled => self.time_indices.contains(&time_index),
            ESampleTrackMode::Complete => {
                time_index >= 0 && time_index < self.num_times_in_container
            }
            ESampleTrackMode::Invalid | ESampleTrackMode::Raw => false,
        }
    }

    /// Advance container time count and record a sparse time index when a new value is appended.
    pub fn add_time_index(&mut self, only_increase_upper_bound: bool) {
        let next_time = self.num_times_in_container;
        self.num_times_in_container += 1;
        if only_increase_upper_bound {
            return;
        }
        match self.mode {
            ESampleTrackMode::Invalid => {
                self.mode = ESampleTrackMode::Singleton;
                self.time_indices.clear();
                self.time_indices.push(next_time);
            }
            ESampleTrackMode::Singleton => {
                self.mode = ESampleTrackMode::Sampled;
                if self.time_indices.is_empty() {
                    self.time_indices.push(0);
                }
                self.time_indices.push(next_time);
            }
            ESampleTrackMode::Sampled => {
                self.time_indices.push(next_time);
            }
            ESampleTrackMode::Complete | ESampleTrackMode::Raw => {}
        }
    }

    /// Return true when an atlas indirection table maps sample indices to unique values.
    pub fn uses_atlas(&self) -> bool {
        !self.atlas.is_empty()
    }

    /// Map a sample index through the atlas if present.
    pub fn resolve_value_index(&self, sample_index: usize) -> usize {
        if let Some(&mapped) = self.atlas.get(sample_index)
            && mapped >= 0
        {
            return mapped as usize;
        }
        sample_index
    }

    /// Reset time indices, atlas, and mode back to invalid.
    pub fn reset(&mut self) {
        self.mode = ESampleTrackMode::Invalid;
        self.num_times_in_container = 0;
        self.time_indices.clear();
        self.atlas.clear();
        self.referenced_track_index = None;
    }

    /// Shrink internal buffers to fit active data.
    pub fn shrink(&mut self) {
        if !matches!(self.mode, ESampleTrackMode::Sampled | ESampleTrackMode::Raw) {
            self.time_indices.clear();
        }
        self.time_indices.shrink_to_fit();
        self.atlas.shrink_to_fit();
    }
}
