use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use hashbrown::HashMap;
use parking_lot::RwLock;

/// Registration category bitmask matching UE `ENiagaraTypeRegistryFlags`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FNiagaraTypeRegistryFlags(pub u32);

impl FNiagaraTypeRegistryFlags {
    pub const NONE: Self = Self(0);
    pub const ALLOW_USER_VARIABLE: Self = Self(1 << 0);
    pub const ALLOW_SYSTEM_VARIABLE: Self = Self(1 << 1);
    pub const ALLOW_EMITTER_VARIABLE: Self = Self(1 << 2);
    pub const ALLOW_PARTICLE_VARIABLE: Self = Self(1 << 3);
    pub const ALLOW_ANY_VARIABLE: Self = Self((1 << 0) | (1 << 1) | (1 << 2) | (1 << 3));
    pub const ALLOW_PARAMETER: Self = Self(1 << 4);
    pub const ALLOW_PAYLOAD: Self = Self(1 << 5);
    pub const IS_USER_DEFINED: Self = Self(1 << 6);

    /// Return whether `self` contains all bits of `flag`.
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Combine two flag bitmasks.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Core Niagara built-in types matching UE `ENiagaraCoreType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ENiagaraCoreType {
    ParameterMap = 0,
    Id = 1,
    RandInfo = 2,
    Numeric = 3,
    Float = 4,
    Bool = 5,
    Int = 6,
    Vec2 = 7,
    Vec3 = 8,
    Vec4 = 9,
    Color = 10,
    Position = 11,
    Quat = 12,
    Matrix4 = 13,
    Wildcard = 14,
    Half = 15,
    HalfVec2 = 16,
    HalfVec3 = 17,
    HalfVec4 = 18,
    UObject = 19,
    UMaterial = 20,
    UTexture = 21,
    UTextureRenderTarget = 22,
    UStaticMesh = 23,
    USimCache = 24,
    CollisionEvent = 25,
    Double = 26,
    Vector2D = 27,
    Vector = 28,
    Vector4 = 29,
    QuatD = 30,
}

impl ENiagaraCoreType {
    /// Return all 31 built-in core types in canonical UE 6 order.
    pub const ALL: [Self; 31] = [
        Self::ParameterMap,
        Self::Id,
        Self::RandInfo,
        Self::Numeric,
        Self::Float,
        Self::Bool,
        Self::Int,
        Self::Vec2,
        Self::Vec3,
        Self::Vec4,
        Self::Color,
        Self::Position,
        Self::Quat,
        Self::Matrix4,
        Self::Wildcard,
        Self::Half,
        Self::HalfVec2,
        Self::HalfVec3,
        Self::HalfVec4,
        Self::UObject,
        Self::UMaterial,
        Self::UTexture,
        Self::UTextureRenderTarget,
        Self::UStaticMesh,
        Self::USimCache,
        Self::CollisionEvent,
        Self::Double,
        Self::Vector2D,
        Self::Vector,
        Self::Vector4,
        Self::QuatD,
    ];

    /// Return the canonical UE path for this core type.
    pub const fn path(self) -> &'static str {
        match self {
            Self::ParameterMap => "/Script/Niagara.NiagaraParameterMap",
            Self::Id => "/Script/Niagara.NiagaraID",
            Self::RandInfo => "/Script/Niagara.NiagaraRandInfo",
            Self::Numeric => "/Script/Niagara.NiagaraNumeric",
            Self::Float => "/Script/Niagara.NiagaraFloat",
            Self::Bool => "/Script/Niagara.NiagaraBool",
            Self::Int => "/Script/Niagara.NiagaraInt32",
            Self::Vec2 => "/Script/CoreUObject.Vector2f",
            Self::Vec3 => "/Script/CoreUObject.Vector3f",
            Self::Vec4 => "/Script/CoreUObject.Vector4f",
            Self::Color => "/Script/CoreUObject.LinearColor",
            Self::Position => "/Script/Niagara.NiagaraPosition",
            Self::Quat => "/Script/CoreUObject.Quat4f",
            Self::Matrix4 => "/Script/Niagara.NiagaraMatrix",
            Self::Wildcard => "/Script/Niagara.NiagaraWildcard",
            Self::Half => "/Script/Niagara.NiagaraHalf",
            Self::HalfVec2 => "/Script/Niagara.NiagaraHalfVector2",
            Self::HalfVec3 => "/Script/Niagara.NiagaraHalfVector3",
            Self::HalfVec4 => "/Script/Niagara.NiagaraHalfVector4",
            Self::UObject => "/Script/CoreUObject.Object",
            Self::UMaterial => "/Script/Engine.MaterialInterface",
            Self::UTexture => "/Script/Engine.Texture",
            Self::UTextureRenderTarget => "/Script/Engine.TextureRenderTarget",
            Self::UStaticMesh => "/Script/Engine.StaticMesh",
            Self::USimCache => "/Script/Niagara.NiagaraSimCache",
            Self::CollisionEvent => "/Script/Niagara.NiagaraCollisionEventPayload",
            Self::Double => "/Script/Niagara.NiagaraDouble",
            Self::Vector2D => "/Script/CoreUObject.Vector2D",
            Self::Vector => "/Script/CoreUObject.Vector",
            Self::Vector4 => "/Script/CoreUObject.Vector4",
            Self::QuatD => "/Script/CoreUObject.Quat",
        }
    }
}

/// Underlying object kind for a registered Niagara type definition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraUnderlyingType {
    #[default]
    Invalid = 0,
    Struct = 1,
    Enum = 2,
    Class = 3,
}

/// Conversion step kind for LWC-to-SWC struct layout mapping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraStructConversionType {
    #[default]
    CopyOnly,
    DoubleToFloat,
    Vector2,
    Vector3,
    Vector4,
    Quat,
}

/// Single field conversion entry inside `FNiagaraLwcStructConverter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraStructConversionStep {
    pub lwc_bytes: u32,
    pub lwc_offset: u32,
    pub simulation_bytes: u32,
    pub simulation_offset: u32,
    pub conversion_type: ENiagaraStructConversionType,
}

/// LWC-to-SWC struct converter registered per Niagara type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraLwcStructConverter {
    pub steps: Vec<FNiagaraStructConversionStep>,
}

impl FNiagaraLwcStructConverter {
    /// Append one conversion step.
    pub fn add_conversion_step(
        &mut self,
        lwc_bytes: u32,
        lwc_offset: u32,
        simulation_bytes: u32,
        simulation_offset: u32,
        conversion_type: ENiagaraStructConversionType,
    ) {
        self.steps.push(FNiagaraStructConversionStep {
            lwc_bytes,
            lwc_offset,
            simulation_bytes,
            simulation_offset,
            conversion_type,
        });
    }

    /// Return whether at least one conversion step is registered.
    pub fn is_valid(&self) -> bool {
        !self.steps.is_empty()
    }
}

/// Registered Niagara type descriptor carrying path, object identity, flags, and cached slot hint.
#[derive(Debug)]
pub struct FNiagaraRegisteredTypeDef {
    pub object_id: u64,
    pub package_path: String,
    pub name: String,
    pub underlying_type: ENiagaraUnderlyingType,
    pub type_flags: u32,
    cached_index: AtomicI32,
}

impl Clone for FNiagaraRegisteredTypeDef {
    /// Clone type metadata including the relaxed cached slot index hint.
    fn clone(&self) -> Self {
        Self {
            object_id: self.object_id,
            package_path: self.package_path.clone(),
            name: self.name.clone(),
            underlying_type: self.underlying_type,
            type_flags: self.type_flags,
            cached_index: AtomicI32::new(self.cached_index.load(Ordering::Relaxed)),
        }
    }
}

impl PartialEq for FNiagaraRegisteredTypeDef {
    /// Compare object identity, underlying type, and type flags (ignoring cached slot hint).
    fn eq(&self, other: &Self) -> bool {
        self.object_id == other.object_id
            && self.underlying_type == other.underlying_type
            && self.type_flags == other.type_flags
    }
}

impl Eq for FNiagaraRegisteredTypeDef {}

impl Default for FNiagaraRegisteredTypeDef {
    /// Construct an invalid empty type definition.
    fn default() -> Self {
        Self {
            object_id: 0,
            package_path: String::new(),
            name: String::new(),
            underlying_type: ENiagaraUnderlyingType::Invalid,
            type_flags: 0,
            cached_index: AtomicI32::new(-1),
        }
    }
}

impl FNiagaraRegisteredTypeDef {
    /// Construct a valid registered type definition with an explicit object ID and package path.
    pub fn new(
        object_id: u64,
        package_path: impl Into<String>,
        name: impl Into<String>,
        underlying_type: ENiagaraUnderlyingType,
    ) -> Self {
        Self {
            object_id,
            package_path: package_path.into(),
            name: name.into(),
            underlying_type,
            type_flags: 0,
            cached_index: AtomicI32::new(-1),
        }
    }

    /// Return whether this type definition refers to a valid object.
    pub fn is_valid(&self) -> bool {
        self.object_id != 0 && self.underlying_type != ENiagaraUnderlyingType::Invalid
    }

    /// Return the full path projection key used for slot rebinding across remounts.
    pub fn projection_key(&self) -> FTypeDefProjection {
        FTypeDefProjection {
            package_path: self.package_path.clone(),
            name: self.name.clone(),
            type_flags: self.type_flags,
            underlying_type: self.underlying_type,
        }
    }

    /// Return the relaxed cached slot index hint (`-1` if unset).
    pub fn cached_index(&self) -> i32 {
        self.cached_index.load(Ordering::Relaxed)
    }

    /// Store a relaxed cached slot index hint.
    pub fn store_cached_index(&self, idx: i32) {
        self.cached_index.store(idx, Ordering::Relaxed);
    }
}

/// Stable path-based identity key letting a recreated type at the same path reclaim its slot.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FTypeDefProjection {
    pub package_path: String,
    pub name: String,
    pub type_flags: u32,
    pub underlying_type: ENiagaraUnderlyingType,
}

/// Stable integer handle indexing a slot in `FNiagaraTypeRegistry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FNiagaraTypeDefinitionHandle(pub i32);

impl Default for FNiagaraTypeDefinitionHandle {
    /// Construct an invalid handle (`-1`).
    fn default() -> Self {
        Self(-1)
    }
}

impl FNiagaraTypeDefinitionHandle {
    /// Return whether this handle refers to a non-negative slot index.
    pub const fn is_valid(self) -> bool {
        self.0 >= 0
    }
}

/// One slot in the registry; published entries are wrapped in `Arc` so readers stay valid.
#[derive(Clone, Debug)]
struct FTypeRegistryEntry {
    definition: Arc<FNiagaraRegisteredTypeDef>,
    struct_converter: FNiagaraLwcStructConverter,
    flags: FNiagaraTypeRegistryFlags,
    b_unmounted: bool,
}

/// Internal state protected by `RwLock` for thread-safe concurrent registration and resolution.
#[derive(Default)]
struct FTypeRegistryState {
    slots: Vec<FTypeRegistryEntry>,
    projection_to_slot: HashMap<FTypeDefProjection, i32>,
    object_to_slot: HashMap<u64, i32>,
    suspend_unmount_depth: u32,
    deferred_unmount_paths: Vec<String>,
    core_handles: Vec<FNiagaraTypeDefinitionHandle>,
}

/// Thread-safe Niagara type registry matching UE 6 `FNiagaraTypeRegistry` slot/rebind/unmount semantics.
pub struct FNiagaraTypeRegistry {
    state: RwLock<FTypeRegistryState>,
    invalid_type: Arc<FNiagaraRegisteredTypeDef>,
}

impl Default for FNiagaraTypeRegistry {
    /// Construct a type registry pre-populated with all 31 UE 6 core types.
    fn default() -> Self {
        Self::new()
    }
}

impl FNiagaraTypeRegistry {
    /// Construct a new type registry pre-populated with all 31 core Niagara types.
    pub fn new() -> Self {
        let registry = Self {
            state: RwLock::new(FTypeRegistryState::default()),
            invalid_type: Arc::new(FNiagaraRegisteredTypeDef::default()),
        };
        let mut core_handles = Vec::with_capacity(ENiagaraCoreType::ALL.len());
        for (idx, core) in ENiagaraCoreType::ALL.iter().enumerate() {
            let full = core.path();
            let (pkg, name) = full.rsplit_once('.').unwrap_or(("/Script/Niagara", full));
            let underlying = if matches!(
                core,
                ENiagaraCoreType::UObject
                    | ENiagaraCoreType::UMaterial
                    | ENiagaraCoreType::UTexture
                    | ENiagaraCoreType::UTextureRenderTarget
                    | ENiagaraCoreType::UStaticMesh
                    | ENiagaraCoreType::USimCache
            ) {
                ENiagaraUnderlyingType::Class
            } else {
                ENiagaraUnderlyingType::Struct
            };
            let def = FNiagaraRegisteredTypeDef::new(
                (idx as u64) + 1,
                format!("{pkg}/"),
                name,
                underlying,
            );
            let handle = registry.register(&def, FNiagaraTypeRegistryFlags::ALLOW_ANY_VARIABLE);
            core_handles.push(handle);
        }
        registry.state.write().core_handles = core_handles;
        registry
    }

    /// Return the handle for a built-in `ENiagaraCoreType`.
    pub fn get_core_type_handle(&self, core: ENiagaraCoreType) -> FNiagaraTypeDefinitionHandle {
        self.state
            .read()
            .core_handles
            .get(core as usize)
            .copied()
            .unwrap_or_default()
    }

    /// Register a type (or rebind an unmounted slot at the same path) and return its stable handle.
    pub fn register(
        &self,
        new_type: &FNiagaraRegisteredTypeDef,
        flags: FNiagaraTypeRegistryFlags,
    ) -> FNiagaraTypeDefinitionHandle {
        if !new_type.is_valid() {
            return FNiagaraTypeDefinitionHandle::default();
        }
        // Fast read-locked check via cached slot index hint (ignores stale indices cleanly)
        let hint = new_type.cached_index();
        if hint >= 0 {
            let guard = self.state.read();
            if let Some(entry) = guard.slots.get(hint as usize)
                && !entry.b_unmounted
                && entry.definition.object_id == new_type.object_id
                && entry.definition.package_path == new_type.package_path
                && entry.definition.name == new_type.name
                && entry.flags.contains(flags)
            {
                return FNiagaraTypeDefinitionHandle(hint);
            }
        }

        let proj = new_type.projection_key();
        let mut guard = self.state.write();

        // Check exact object identity + path match first
        if let Some(&slot_idx) = guard.object_to_slot.get(&new_type.object_id)
            && let Some(entry) = guard.slots.get_mut(slot_idx as usize)
            && entry.definition.projection_key() == proj
        {
            entry.flags = entry.flags.union(flags);
            new_type.store_cached_index(slot_idx);
            return FNiagaraTypeDefinitionHandle(slot_idx);
        }

        // Check path projection (rebinds a recreated type at the same path into its old slot!)
        if let Some(&slot_idx) = guard.projection_to_slot.get(&proj)
            && let Some(entry) = guard.slots.get_mut(slot_idx as usize)
        {
            let old_obj = entry.definition.object_id;
            if entry.b_unmounted && old_obj != new_type.object_id {
                let cloned = new_type.clone();
                cloned.store_cached_index(slot_idx);
                entry.definition = Arc::new(cloned);
                entry.b_unmounted = false;
                entry.flags = entry.flags.union(flags);
                guard.object_to_slot.remove(&old_obj);
                guard.object_to_slot.insert(new_type.object_id, slot_idx);
                new_type.store_cached_index(slot_idx);
                return FNiagaraTypeDefinitionHandle(slot_idx);
            }
            if old_obj == new_type.object_id {
                entry.flags = entry.flags.union(flags);
                new_type.store_cached_index(slot_idx);
                return FNiagaraTypeDefinitionHandle(slot_idx);
            }
        }

        // Allocate a brand new permanent slot
        let slot_idx = guard.slots.len() as i32;
        let cloned = new_type.clone();
        cloned.store_cached_index(slot_idx);
        guard.slots.push(FTypeRegistryEntry {
            definition: Arc::new(cloned),
            struct_converter: FNiagaraLwcStructConverter::default(),
            flags,
            b_unmounted: false,
        });
        guard.projection_to_slot.insert(proj, slot_idx);
        guard.object_to_slot.insert(new_type.object_id, slot_idx);
        new_type.store_cached_index(slot_idx);
        FNiagaraTypeDefinitionHandle(slot_idx)
    }

    /// Resolve a handle to its published immutable definition snapshot (or invalid type).
    pub fn resolve(&self, handle: FNiagaraTypeDefinitionHandle) -> Arc<FNiagaraRegisteredTypeDef> {
        if !handle.is_valid() {
            return Arc::clone(&self.invalid_type);
        }
        let guard = self.state.read();
        guard.slots.get(handle.0 as usize).map_or_else(
            || Arc::clone(&self.invalid_type),
            |e| Arc::clone(&e.definition),
        )
    }

    /// Return all currently mounted registered types in slot order.
    pub fn get_registered_types(&self) -> Vec<Arc<FNiagaraRegisteredTypeDef>> {
        self.state
            .read()
            .slots
            .iter()
            .filter(|e| !e.b_unmounted)
            .map(|e| Arc::clone(&e.definition))
            .collect()
    }

    /// Return all currently mounted types matching `required_flag`.
    pub fn get_registered_types_with_flag(
        &self,
        required_flag: FNiagaraTypeRegistryFlags,
    ) -> Vec<Arc<FNiagaraRegisteredTypeDef>> {
        self.state
            .read()
            .slots
            .iter()
            .filter(|e| !e.b_unmounted && e.flags.contains(required_flag))
            .map(|e| Arc::clone(&e.definition))
            .collect()
    }

    /// Remove user-defined types from category lists while keeping existing handles valid.
    pub fn clear_user_defined_registry(&self) {
        let mut guard = self.state.write();
        for entry in &mut guard.slots {
            if entry
                .flags
                .contains(FNiagaraTypeRegistryFlags::IS_USER_DEFINED)
            {
                entry.flags = FNiagaraTypeRegistryFlags::NONE;
            }
        }
    }

    /// Register an LWC struct converter for a type handle.
    pub fn register_struct_converter(
        &self,
        handle: FNiagaraTypeDefinitionHandle,
        converter: FNiagaraLwcStructConverter,
    ) {
        if !handle.is_valid() {
            return;
        }
        let mut guard = self.state.write();
        if let Some(entry) = guard.slots.get_mut(handle.0 as usize) {
            entry.struct_converter = converter;
        }
    }

    /// Retrieve the LWC struct converter for a type handle (persists while unmounted).
    pub fn get_struct_converter(
        &self,
        handle: FNiagaraTypeDefinitionHandle,
    ) -> FNiagaraLwcStructConverter {
        if !handle.is_valid() {
            return FNiagaraLwcStructConverter::default();
        }
        self.state
            .read()
            .slots
            .get(handle.0 as usize)
            .map(|e| e.struct_converter.clone())
            .unwrap_or_default()
    }

    /// Return whether `object_id` belongs to any registered slot (including unmounted slots).
    pub fn is_registered_type_object(&self, object_id: u64) -> bool {
        if object_id == 0 {
            return false;
        }
        self.state.read().object_to_slot.contains_key(&object_id)
    }

    /// Return whether any registered type (including unmounted) satisfies `predicate`.
    pub fn any_registered_type_object<F>(&self, mut predicate: F) -> bool
    where
        F: FnMut(&FNiagaraRegisteredTypeDef) -> bool,
    {
        self.state
            .read()
            .slots
            .iter()
            .any(|e| predicate(&e.definition))
    }

    /// Unmount every registered type whose package path starts with `asset_path` (or defer if suspended).
    pub fn invalidate_types_by_path(&self, asset_path: &str) {
        let mut guard = self.state.write();
        if guard.suspend_unmount_depth > 0 {
            guard.deferred_unmount_paths.push(asset_path.to_string());
            return;
        }
        apply_unmount(&mut guard, asset_path);
    }

    /// Suspend plugin unmounting until the returned guard is dropped.
    pub fn suspend_plugin_unmounting(&self) -> FSuspendPluginUnmountingGuard<'_> {
        self.state.write().suspend_unmount_depth += 1;
        FSuspendPluginUnmountingGuard { registry: self }
    }
}

/// Apply path-prefix unmount to matching slots in `state`.
fn apply_unmount(state: &mut FTypeRegistryState, asset_path: &str) {
    for entry in &mut state.slots {
        if entry.definition.package_path.starts_with(asset_path) {
            entry.b_unmounted = true;
        }
    }
}

/// RAII scope guard deferring plugin unmounts matching UE `FSuspendPluginUnmounting`.
pub struct FSuspendPluginUnmountingGuard<'a> {
    registry: &'a FNiagaraTypeRegistry,
}

impl Drop for FSuspendPluginUnmountingGuard<'_> {
    /// Flush deferred unmounts once the outermost suspension scope exits.
    fn drop(&mut self) {
        let mut guard = self.registry.state.write();
        guard.suspend_unmount_depth = guard.suspend_unmount_depth.saturating_sub(1);
        if guard.suspend_unmount_depth == 0 {
            let paths = std::mem::take(&mut guard.deferred_unmount_paths);
            for path in paths {
                apply_unmount(&mut guard, &path);
            }
        }
    }
}
