use std::hash::{Hash, Hasher};
use std::sync::Arc;

use hashbrown::HashMap;
use slotmap::{DefaultKey, Key, SlotMap};
use smallvec::SmallVec;

use crate::niagara_data_channel::{
    ENiagaraResourceAccess, ETickingGroup, FNiagaraDataChannelGameData, INiagaraDataChannelHandler,
    UNiagaraDataChannel,
};

/// Non-owning generational object key matching UE `FObjectKey` semantics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FObjectKey {
    object_index: u32,
    serial_number: u32,
}

impl FObjectKey {
    /// Construct a null object key equivalent to `FObjectKey(nullptr)`.
    pub const fn null() -> Self {
        Self {
            object_index: 0,
            serial_number: 0,
        }
    }

    /// Construct an object key from an index and non-zero generation serial number.
    pub const fn from_parts(object_index: u32, serial_number: u32) -> Self {
        Self {
            object_index,
            serial_number,
        }
    }

    /// Construct an object key from a `slotmap` generational handle.
    pub fn from_slot_key(key: DefaultKey) -> Self {
        let raw = key.data().as_ffi();
        Self {
            object_index: (raw & 0xffff_ffff) as u32,
            serial_number: (raw >> 32) as u32,
        }
    }

    /// Return whether this key represents a null object.
    pub const fn is_null(&self) -> bool {
        self.object_index == 0 && self.serial_number == 0
    }
}

/// Lightweight generational object registry supporting GC-safe `FObjectKey` tests and routing.
#[derive(Debug, Default)]
pub struct FNDCObjectRegistry {
    objects: SlotMap<DefaultKey, FNDCRegisteredObject>,
}

/// Metadata for a registered object in `FNDCObjectRegistry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNDCRegisteredObject {
    pub name: FNDCName,
    pub outer: FObjectKey,
    pub pending_garbage: bool,
}

impl FNDCObjectRegistry {
    /// Create an empty object registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocate a new live object with an optional outer and name, returning its handle and key.
    pub fn new_object(&mut self, outer: FObjectKey, name: FNDCName) -> (DefaultKey, FObjectKey) {
        let handle = self.objects.insert(FNDCRegisteredObject {
            name,
            outer,
            pending_garbage: false,
        });
        (handle, FObjectKey::from_slot_key(handle))
    }

    /// Mark an object as pending garbage collection.
    pub fn mark_as_garbage(&mut self, handle: DefaultKey) {
        if let Some(obj) = self.objects.get_mut(handle) {
            obj.pending_garbage = true;
        }
    }

    /// Collect all objects marked as garbage, retiring their generational keys permanently.
    pub fn collect_garbage(&mut self) -> usize {
        let mut collected = 0usize;
        self.objects.retain(|_, obj| {
            if obj.pending_garbage {
                collected += 1;
                false
            } else {
                true
            }
        });
        collected
    }

    /// Return whether an object handle is currently alive and not pending garbage.
    pub fn is_valid(&self, handle: DefaultKey) -> bool {
        self.objects
            .get(handle)
            .is_some_and(|obj| !obj.pending_garbage)
    }

    /// Look up the name of a live object.
    pub fn get_name(&self, handle: DefaultKey) -> Option<FNDCName> {
        self.objects.get(handle).map(|obj| obj.name)
    }
}

/// Case-insensitive name index paired with a numeric suffix matching UE `FName`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FNDCName {
    pub comparison_index: u32,
    pub number: u32,
}

impl FNDCName {
    /// Construct a name from a string stem and optional instance number.
    pub fn new(stem: &str, number: u32) -> Self {
        let mut h: u32 = 0x811c_9dc5;
        for b in stem.bytes() {
            h ^= u32::from(b.to_ascii_lowercase());
            h = h.wrapping_mul(0x0100_0193);
        }
        Self {
            comparison_index: h,
            number,
        }
    }
}

/// Map-routing key separating POD byte payload from non-owning object identities.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDCMapKey {
    pub key_data: SmallVec<[u8; 64]>,
    pub key_objects: SmallVec<[FObjectKey; 1]>,
}

impl Hash for FNDCMapKey {
    /// Hash byte data and object keys separately matching UE `GetTypeHash(FNDCMapKey)`.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key_data.hash(state);
        self.key_objects.hash(state);
    }
}

impl FNDCMapKey {
    /// Construct an empty map key.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Writer utility that appends POD bytes, names, and object keys into an `FNDCMapKey`.
pub struct FNDCMapKeyWriter<'a> {
    dest_key: &'a mut FNDCMapKey,
}

impl<'a> FNDCMapKeyWriter<'a> {
    /// Create a key writer targeting `dest_key`.
    pub fn new(dest_key: &'a mut FNDCMapKey) -> Self {
        Self { dest_key }
    }

    /// Append raw little-endian POD bytes into `key_data`.
    pub fn write_pod_bytes(&mut self, bytes: &[u8]) {
        self.dest_key.key_data.extend_from_slice(bytes);
    }

    /// Append a `u32` scalar into `key_data`.
    pub fn write_u32(&mut self, value: u32) {
        self.write_pod_bytes(&value.to_le_bytes());
    }

    /// Append an `i32` scalar into `key_data`.
    pub fn write_i32(&mut self, value: i32) {
        self.write_pod_bytes(&value.to_le_bytes());
    }

    /// Append a `u64` scalar into `key_data`.
    pub fn write_u64(&mut self, value: u64) {
        self.write_pod_bytes(&value.to_le_bytes());
    }

    /// Append a non-UObject pointer address on the POD byte path.
    pub fn write_pod_pointer_addr(&mut self, addr: usize) {
        self.write_pod_bytes(&addr.to_ne_bytes());
    }

    /// Append a numbered name by writing both its comparison index and instance number.
    pub fn write_name(&mut self, name: FNDCName) {
        self.write_u32(name.comparison_index);
        self.write_u32(name.number);
    }

    /// Append a generational `FObjectKey` into `key_objects` without retaining the object.
    pub fn write_object_key(&mut self, key: FObjectKey) {
        self.dest_key.key_objects.push(key);
    }

    /// Append an optional object key, encoding `None` identically to `FObjectKey::null()`.
    pub fn write_optional_object(&mut self, key: Option<FObjectKey>) {
        self.write_object_key(key.unwrap_or_else(FObjectKey::null));
    }

    /// Append a slice of system object keys in order.
    pub fn write_system_collection(&mut self, systems: &[FObjectKey]) {
        for &sys in systems {
            self.write_object_key(sys);
        }
    }
}

/// Access context passed to map-based data channel handlers for routing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDCAccessContextMapBase {
    pub owning_component: Option<FObjectKey>,
    pub routing_object: Option<FObjectKey>,
    pub routing_name: Option<FNDCName>,
    pub routing_tag: u32,
    pub location: [f64; 3],
    pub system_to_spawn: Option<FObjectKey>,
    pub b_override_system_to_spawn: bool,
    pub b_override_location: bool,
    pub spawned_systems: Vec<u64>,
}

/// One routed entry stored inside `UNiagaraDataChannelHandlerMapBase`.
#[derive(Clone, Debug)]
pub struct FNDCMapEntryBase {
    pub index: usize,
    pub key: FNDCMapKey,
    pub data: FNiagaraDataChannelGameData,
    pub spawned_components: Vec<u64>,
    pub last_used_time: f32,
    pub active: bool,
}

impl FNDCMapEntryBase {
    /// Initialize or reactivate an entry for `key`.
    pub fn init(&mut self, key: FNDCMapKey, channel: &UNiagaraDataChannel) {
        self.key = key;
        self.data = channel.create_game_data();
        self.spawned_components.clear();
        self.last_used_time = 0.0;
        self.active = true;
    }

    /// Reset an entry as it returns to the free pool.
    pub fn reset(&mut self) {
        self.data.empty();
        self.spawned_components.clear();
        self.last_used_time = 0.0;
        self.active = false;
    }

    /// Advance this entry by one frame, returning `false` when it has expired unused.
    pub fn begin_frame(&mut self, delta_time: f32, keep_previous: bool, idle_timeout: f32) -> bool {
        self.data.begin_frame(keep_previous);
        if self.data.num() == 0 && self.data.prev_num() == 0 && self.spawned_components.is_empty() {
            self.last_used_time += delta_time.max(0.0);
            if idle_timeout > 0.0 && self.last_used_time >= idle_timeout {
                return false;
            }
        } else {
            self.last_used_time = 0.0;
        }
        true
    }
}

/// Map-routed data channel handler subdividing payloads by customizable `FNDCMapKey`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataChannelHandlerMapBase {
    channel: Option<Arc<UNiagaraDataChannel>>,
    default_system_to_spawn: Option<FObjectKey>,
    entry_pool: Vec<FNDCMapEntryBase>,
    active_entries: HashMap<FNDCMapKey, usize>,
    free_entries: Vec<usize>,
    spawned_components_to_entry: HashMap<u64, usize>,
    entry_idle_timeout: f32,
    clean_free_entries_timer: f32,
    next_spawned_component_id: u64,
    frames: u64,
    ticks: u64,
}

impl Default for UNiagaraDataChannelHandlerMapBase {
    /// Construct a map-based data channel handler with UE 6 defaults.
    fn default() -> Self {
        Self {
            channel: None,
            default_system_to_spawn: None,
            entry_pool: Vec::new(),
            active_entries: HashMap::new(),
            free_entries: Vec::new(),
            spawned_components_to_entry: HashMap::new(),
            entry_idle_timeout: 5.0,
            clean_free_entries_timer: 0.0,
            next_spawned_component_id: 1,
            frames: 0,
            ticks: 0,
        }
    }
}

impl UNiagaraDataChannelHandlerMapBase {
    /// Construct a map-based handler with an optional default system to spawn.
    pub fn new(default_system_to_spawn: Option<FObjectKey>) -> Self {
        Self {
            default_system_to_spawn,
            ..Default::default()
        }
    }

    /// Configure the inactivity timeout before an empty entry returns to the free pool.
    pub fn set_entry_idle_timeout(&mut self, seconds: f32) {
        self.entry_idle_timeout = seconds.max(0.0);
    }

    /// Resolve the system asset key to spawn for `access_context`.
    pub fn get_system_to_spawn(
        &self,
        access_context: &FNDCAccessContextMapBase,
    ) -> Option<FObjectKey> {
        if access_context.b_override_system_to_spawn {
            access_context.system_to_spawn
        } else {
            self.default_system_to_spawn
        }
    }

    /// Generate a routing key from `access_context`.
    pub fn generate_key(&self, access_context: &FNDCAccessContextMapBase) -> FNDCMapKey {
        let mut key = FNDCMapKey::new();
        let mut writer = FNDCMapKeyWriter::new(&mut key);
        writer.write_u32(access_context.routing_tag);
        if let Some(name) = access_context.routing_name {
            writer.write_name(name);
        }
        writer.write_optional_object(access_context.routing_object);
        writer.write_optional_object(self.get_system_to_spawn(access_context));
        key
    }

    /// Find an existing entry or allocate/recycle one for `access_context`.
    pub fn find_or_add_entry(
        &mut self,
        access_context: &mut FNDCAccessContextMapBase,
        access_type: ENiagaraResourceAccess,
    ) -> Option<usize> {
        let channel = self.channel.as_ref()?.clone();
        let key = self.generate_key(access_context);
        if let Some(&idx) = self.active_entries.get(&key) {
            if let Some(entry) = self.entry_pool.get_mut(idx) {
                entry.last_used_time = 0.0;
            }
            return Some(idx);
        }
        if access_type == ENiagaraResourceAccess::ReadOnly {
            return None;
        }
        let idx = if let Some(free_idx) = self.free_entries.pop() {
            self.entry_pool[free_idx].init(key.clone(), &channel);
            free_idx
        } else {
            let new_idx = self.entry_pool.len();
            self.entry_pool.push(FNDCMapEntryBase {
                index: new_idx,
                key: key.clone(),
                data: channel.create_game_data(),
                spawned_components: Vec::new(),
                last_used_time: 0.0,
                active: true,
            });
            new_idx
        };
        if self.get_system_to_spawn(access_context).is_some() {
            let comp_id = self.next_spawned_component_id;
            self.next_spawned_component_id += 1;
            self.entry_pool[idx].spawned_components.push(comp_id);
            self.spawned_components_to_entry.insert(comp_id, idx);
            access_context.spawned_systems.push(comp_id);
        }
        self.active_entries.insert(key, idx);
        Some(idx)
    }

    /// Look up the entry owning a spawned handler component ID.
    pub fn find_entry_for_spawned_component(&self, component_id: u64) -> Option<usize> {
        self.spawned_components_to_entry.get(&component_id).copied()
    }

    /// Access an entry by pool index.
    pub fn get_entry(&self, index: usize) -> Option<&FNDCMapEntryBase> {
        self.entry_pool.get(index)
    }

    /// Mutably access an entry by pool index.
    pub fn get_entry_mut(&mut self, index: usize) -> Option<&mut FNDCMapEntryBase> {
        self.entry_pool.get_mut(index)
    }

    /// Return the number of currently active routed entries.
    pub fn active_entry_count(&self) -> usize {
        self.active_entries.len()
    }

    /// Return the number of pooled inactive entries ready for reuse.
    pub fn free_entry_count(&self) -> usize {
        self.free_entries.len()
    }
}

impl INiagaraDataChannelHandler for UNiagaraDataChannelHandlerMapBase {
    /// Initialize the map handler for `channel`.
    fn init(&mut self, channel: Arc<UNiagaraDataChannel>) {
        self.cleanup();
        self.channel = Some(channel);
    }

    /// Clean up all active and free map entries.
    fn cleanup(&mut self) {
        for entry in &mut self.entry_pool {
            entry.reset();
        }
        self.entry_pool.clear();
        self.active_entries.clear();
        self.free_entries.clear();
        self.spawned_components_to_entry.clear();
        self.channel = None;
    }

    /// Advance every active map entry and recycle entries that expired unused.
    fn begin_frame(&mut self, delta_seconds: f32) {
        let keep_prev = self
            .channel
            .as_ref()
            .is_some_and(|c| c.keep_previous_frame_data());
        let timeout = self.entry_idle_timeout;
        let mut expired_keys: Vec<(FNDCMapKey, usize)> = Vec::new();
        for (key, &idx) in &self.active_entries {
            if let Some(entry) = self.entry_pool.get_mut(idx)
                && !entry.begin_frame(delta_seconds, keep_prev, timeout)
            {
                expired_keys.push((key.clone(), idx));
            }
        }
        for (key, idx) in expired_keys {
            self.active_entries.remove(&key);
            if let Some(entry) = self.entry_pool.get_mut(idx) {
                for comp_id in &entry.spawned_components {
                    self.spawned_components_to_entry.remove(comp_id);
                }
                entry.reset();
            }
            self.free_entries.push(idx);
        }
        self.clean_free_entries_timer += delta_seconds.max(0.0);
        self.frames += 1;
    }

    /// Advance one tick group for the map handler.
    fn tick(&mut self, _delta_seconds: f32, _tick_group: ETickingGroup) {
        self.ticks += 1;
    }

    /// Finalize the current frame for the map handler.
    fn end_frame(&mut self, _delta_seconds: f32) {}

    /// Return total processed frames.
    fn frame_count(&self) -> u64 {
        self.frames
    }

    /// Return total processed tick-group invocations.
    fn tick_count(&self) -> u64 {
        self.ticks
    }

    /// Map handlers store per-key entries rather than a single global payload.
    fn game_data(&self) -> Option<&FNiagaraDataChannelGameData> {
        None
    }

    /// Map handlers store per-key entries rather than a single global payload.
    fn game_data_mut(&mut self) -> Option<&mut FNiagaraDataChannelGameData> {
        None
    }
}
