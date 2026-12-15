use std::cell::RefCell;
use std::rc::Rc;

/// Shared handle used by audio generators to write sources and read destinations.
pub type FModulationMatrixHandle = Rc<RefCell<FModulationMatrix>>;

/// A modulation source that can be connected to destination patches.
#[derive(Clone, Default)]
pub struct FPatchSource {
    pub id: u32,
    pub name: String,
}

impl FPatchSource {
    /// Create a source with a patch source ID.
    pub fn new(id: u32) -> Self {
        Self {
            id,
            name: String::new(),
        }
    }

    /// Store a debug name for the source.
    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_owned();
    }
}

/// A modulation destination with its stage and depth.
#[derive(Clone)]
pub struct FPatchDestination {
    pub id: u32,
    pub stage: i32,
    pub depth: f32,
    pub name: String,
}

impl Default for FPatchDestination {
    /// Create an invalid destination with neutral depth.
    fn default() -> Self {
        Self {
            id: u32::MAX,
            stage: -1,
            depth: 0.0,
            name: String::new(),
        }
    }
}

impl FPatchDestination {
    /// Create a destination with a patch destination ID.
    pub fn new(id: u32) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }

    /// Store a debug name for the destination.
    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_owned();
    }
}

/// One source connected to one or more destinations.
#[derive(Clone)]
pub struct FPatch {
    pub source: FPatchSource,
    pub destinations: Vec<FPatchDestination>,
    pub name: String,
    pub enabled: bool,
}

impl Default for FPatch {
    /// Create an empty enabled patch.
    fn default() -> Self {
        Self {
            source: FPatchSource::default(),
            destinations: Vec::new(),
            name: String::new(),
            enabled: true,
        }
    }
}

impl FPatch {
    /// Create a patch from one source to one destination.
    pub fn new(source: FPatchSource, destination: FPatchDestination) -> Self {
        Self {
            source,
            destinations: vec![destination],
            name: String::new(),
            enabled: true,
        }
    }

    /// Store a debug name for the patch.
    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_owned();
    }
}

#[derive(Clone, Copy, Default)]
struct FDestData {
    value: f32,
    dirty: bool,
}

/// Mixes modulation sources into per-voice destinations through patches.
pub struct FModulationMatrix {
    num_voices: usize,
    patches: Vec<Vec<Rc<RefCell<FPatch>>>>,
    sources: Vec<Vec<f32>>,
    destinations: Vec<Vec<FDestData>>,
}

impl Default for FModulationMatrix {
    /// Create a matrix without voices.
    fn default() -> Self {
        Self::new()
    }
}

impl FModulationMatrix {
    /// Create an empty modulation matrix.
    pub fn new() -> Self {
        Self {
            num_voices: 0,
            patches: Vec::new(),
            sources: Vec::new(),
            destinations: Vec::new(),
        }
    }

    /// Initialize storage for a number of voices.
    pub fn init(&mut self, num_voices: usize) {
        self.num_voices = num_voices;
        self.patches = vec![Vec::new(); num_voices];
        self.sources = vec![Vec::new(); num_voices];
        self.destinations = vec![Vec::new(); num_voices];
    }

    /// Validate a voice index and return an error when it is out of range.
    fn check_voice(&self, voice_id: usize) -> Result<(), String> {
        if voice_id < self.num_voices {
            Ok(())
        } else {
            Err(format!(
                "Modulation matrix voice {voice_id} out of range {}",
                self.num_voices
            ))
        }
    }

    /// Return the number of patches attached to a voice.
    pub fn get_num_patches(&self, voice_id: usize) -> Result<usize, String> {
        self.check_voice(voice_id)?;
        Ok(self.patches[voice_id].len())
    }

    /// Allocate a new modulation source for a voice.
    pub fn create_patch_source(&mut self, voice_id: usize) -> Result<FPatchSource, String> {
        self.check_voice(voice_id)?;
        let id = self.sources[voice_id].len() as u32;
        self.sources[voice_id].push(0.0);
        Ok(FPatchSource::new(id))
    }

    /// Allocate a new modulation destination for a voice.
    pub fn create_patch_destination(
        &mut self,
        voice_id: usize,
        stage: i32,
        default_depth: f32,
    ) -> Result<FPatchDestination, String> {
        self.check_voice(voice_id)?;
        let id = self.destinations[voice_id].len() as u32;
        self.destinations[voice_id].push(FDestData::default());
        let mut destination = FPatchDestination::new(id);
        destination.depth = default_depth;
        destination.stage = stage;
        Ok(destination)
    }

    /// Check that a patch references existing sources and destinations.
    fn validate_patch(&self, voice_id: usize, patch: &FPatch) -> bool {
        if patch.source.id as usize >= self.sources[voice_id].len() {
            return false;
        }
        patch
            .destinations
            .iter()
            .all(|destination| (destination.id as usize) < self.destinations[voice_id].len())
    }

    /// Add a patch to a voice when its endpoints are valid.
    pub fn add_patch(
        &mut self,
        voice_id: usize,
        patch: &Rc<RefCell<FPatch>>,
    ) -> Result<bool, String> {
        self.check_voice(voice_id)?;
        if !self.validate_patch(voice_id, &patch.borrow()) {
            return Ok(false);
        }
        self.patches[voice_id].push(Rc::clone(patch));
        Ok(true)
    }

    /// Remove a patch from a voice and clear its destination values.
    pub fn remove_patch(
        &mut self,
        voice_id: usize,
        patch: &Rc<RefCell<FPatch>>,
    ) -> Result<bool, String> {
        self.check_voice(voice_id)?;
        if !self.validate_patch(voice_id, &patch.borrow()) {
            return Ok(false);
        }
        let borrowed = patch.borrow();
        for destination in &borrowed.destinations {
            let data = &mut self.destinations[voice_id][destination.id as usize];
            data.dirty = false;
            data.value = 0.0;
        }
        drop(borrowed);
        if let Some(index) = self.patches[voice_id]
            .iter()
            .position(|candidate| Rc::ptr_eq(candidate, patch))
        {
            self.patches[voice_id].remove(index);
        }
        Ok(true)
    }

    /// Zero every modulation source value.
    pub fn reset_patch_source_state(&mut self) {
        for voice_sources in &mut self.sources {
            voice_sources.fill(0.0);
        }
    }

    /// Remove all patches from a voice and reset its destinations.
    pub fn clear_patches(&mut self, voice_id: usize) -> Result<(), String> {
        self.check_voice(voice_id)?;
        for destination in &mut self.destinations[voice_id] {
            destination.dirty = false;
            destination.value = 0.0;
        }
        self.patches[voice_id].clear();
        Ok(())
    }

    /// Set one modulation source value for a voice.
    pub fn set_source_value(&mut self, voice_id: usize, source: &FPatchSource, value: f32) -> bool {
        if voice_id >= self.num_voices {
            return false;
        }
        if (source.id as usize) < self.sources[voice_id].len() {
            self.sources[voice_id][source.id as usize] = value;
            return true;
        }
        false
    }

    /// Read a destination value when a patch has written it since the last reset.
    pub fn get_destination_value(
        &self,
        voice_id: usize,
        destination: &FPatchDestination,
    ) -> Option<f32> {
        if voice_id >= self.num_voices {
            return None;
        }
        self.destinations[voice_id]
            .get(destination.id as usize)
            .filter(|data| data.dirty)
            .map(|data| data.value)
    }

    /// Reset every destination referenced by a voice patch.
    pub fn reset_destinations(&mut self, voice_id: usize) -> Result<(), String> {
        self.check_voice(voice_id)?;
        for patch in &self.patches[voice_id] {
            let borrowed = patch.borrow();
            for destination in &borrowed.destinations {
                let data = &mut self.destinations[voice_id][destination.id as usize];
                data.dirty = false;
                data.value = 0.0;
            }
        }
        Ok(())
    }

    /// Mix all enabled patches for one voice at the requested stage.
    pub fn update(&mut self, voice_id: usize, stage: i32) -> Result<(), String> {
        self.reset_destinations(voice_id)?;
        let patches = self.patches[voice_id].clone();
        for patch in &patches {
            let borrowed = patch.borrow();
            if !borrowed.enabled {
                continue;
            }
            if stage == -1 {
                continue;
            }
            let mod_value = self.sources[voice_id][borrowed.source.id as usize];
            for destination in &borrowed.destinations {
                if destination.stage == stage {
                    let data = &mut self.destinations[voice_id][destination.id as usize];
                    data.value += mod_value * destination.depth;
                    data.dirty = true;
                }
            }
        }
        Ok(())
    }
}
