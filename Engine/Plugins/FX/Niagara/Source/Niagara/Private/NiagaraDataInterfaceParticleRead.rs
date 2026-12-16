use crate::array_niagara_id::FNiagaraID;
use crate::data_set_accessor::{FNiagaraDataSetAccessor, FNiagaraDataSetAccessorInt32};
use crate::dataset::{FNiagaraDataBuffer, FNiagaraDataSet};

/// Emitter target binding mode matching `ENiagaraDataInterfaceEmitterBindingMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDataInterfaceEmitterBindingMode {
    #[default]
    SelfEmitter,
    Other,
}

/// Emitter binding selector matching `FNiagaraDataInterfaceEmitterBinding`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataInterfaceEmitterBinding {
    pub binding_mode: ENiagaraDataInterfaceEmitterBindingMode,
    pub emitter_name: String,
}

/// Particle attribute value type classification matching `ENiagaraParticleDataValueType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraParticleDataValueType {
    #[default]
    Invalid,
    Int,
    Float,
    Vec2,
    Vec3,
    Vec4,
    Bool,
    Color,
    Quat,
    Id,
    Position,
}

impl ENiagaraParticleDataValueType {
    /// Return UE display label matching `NiagaraParticleDataValueTypeName`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invalid => "INVALID",
            Self::Int => "int",
            Self::Float => "float",
            Self::Vec2 => "vec2",
            Self::Vec3 => "vec3",
            Self::Vec4 => "vec4",
            Self::Bool => "bool",
            Self::Color => "color",
            Self::Position => "position",
            Self::Quat => "quaternion",
            Self::Id => "ID",
        }
    }

    /// Resolve particle attribute type from UE external VM function names.
    pub fn from_function_name(func_name: &str) -> Self {
        match func_name {
            "Get Int By ID" | "Get Int By Index" => Self::Int,
            "Get Bool By ID" | "Get Bool By Index" => Self::Bool,
            "Get Float By ID" | "Get Float By Index" => Self::Float,
            "Get Vector 2D By ID" | "Get Vector 2D By Index" => Self::Vec2,
            "Get Vector By ID" | "Get Vector By Index" => Self::Vec3,
            "Get Vector 4 By ID" | "Get Vector 4 By Index" => Self::Vec4,
            "Get Color By ID" | "Get Color By Index" => Self::Color,
            "Get Position By ID" | "Get Position By Index" => Self::Position,
            "Get Quaternion By ID" | "Get Quaternion By Index" => Self::Quat,
            "Get ID By ID" | "Get ID By Index" => Self::Id,
            _ => Self::Invalid,
        }
    }
}

/// Particle attribute reader data interface matching `UNiagaraDataInterfaceParticleRead`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceParticleRead {
    pub emitter_binding: FNiagaraDataInterfaceEmitterBinding,
    pub b_is_local_space: bool,
}

impl UNiagaraDataInterfaceParticleRead {
    /// Construct a particle reader bound to the owning emitter.
    pub fn new_self() -> Self {
        Self::default()
    }

    /// Construct a particle reader bound to a named sibling emitter.
    pub fn new_for_emitter(emitter_name: impl Into<String>) -> Self {
        Self {
            emitter_binding: FNiagaraDataInterfaceEmitterBinding {
                binding_mode: ENiagaraDataInterfaceEmitterBindingMode::Other,
                emitter_name: emitter_name.into(),
            },
            b_is_local_space: false,
        }
    }

    /// Return whether the bound emitter simulates in local space.
    pub fn get_local_space(&self) -> bool {
        self.b_is_local_space
    }

    /// Return total live particle count in `data_set`'s current buffer.
    pub fn get_num_particles(&self, data_set: &FNiagaraDataSet) -> i32 {
        data_set
            .get_current_data()
            .map(|b| b.get_num_instances() as i32)
            .unwrap_or(0)
    }

    /// Return number of particles spawned in the current frame.
    pub fn get_num_spawned_particles(&self, data_set: &FNiagaraDataSet) -> i32 {
        data_set
            .get_current_data()
            .map(|b| b.get_num_spawned_instances() as i32)
            .unwrap_or(0)
    }

    /// Return persistent `FNiagaraID` of the particle at `spawn_index`.
    pub fn get_spawned_id_at_index(
        &self,
        data_set: &FNiagaraDataSet,
        spawn_index: i32,
    ) -> Option<FNiagaraID> {
        let buf = data_set.get_current_data()?;
        let num_spawned = buf.get_num_spawned_instances() as i32;
        if spawn_index < 0 || spawn_index >= num_spawned {
            return None;
        }
        let num_instances = buf.get_num_instances() as i32;
        let particle_index = (num_instances - num_spawned) + spawn_index;
        self.read_id_by_index(data_set, "ID", particle_index)
    }

    /// Resolve a persistent `FNiagaraID` to its live particle index verifying `acquire_tag`.
    pub fn get_particle_index(&self, data_set: &FNiagaraDataSet, id: FNiagaraID) -> i32 {
        let Some(buf) = data_set.get_current_data() else {
            return -1;
        };
        resolve_id_to_index(data_set, buf, id).unwrap_or(-1)
    }

    /// Look up the raw index stored in `IDToIndexTable` for `id_index` without tag check.
    pub fn get_particle_index_from_id_table(
        &self,
        data_set: &FNiagaraDataSet,
        id_index: i32,
    ) -> i32 {
        let Some(buf) = data_set.get_current_data() else {
            return -1;
        };
        if id_index < 0 {
            return -1;
        }
        buf.get_id_table()
            .get(id_index as usize)
            .copied()
            .unwrap_or(-1)
    }

    /// Read an `i32` particle attribute by persistent `FNiagaraID`.
    pub fn read_int(&self, data_set: &FNiagaraDataSet, attr: &str, id: FNiagaraID) -> Option<i32> {
        let idx = self.get_particle_index(data_set, id);
        self.read_int_by_index(data_set, attr, idx)
    }

    /// Read a `bool` particle attribute by persistent `FNiagaraID`.
    pub fn read_bool(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<bool> {
        let idx = self.get_particle_index(data_set, id);
        self.read_bool_by_index(data_set, attr, idx)
    }

    /// Read an `f32` particle attribute (float or half) by persistent `FNiagaraID`.
    pub fn read_float(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<f32> {
        let idx = self.get_particle_index(data_set, id);
        self.read_float_by_index(data_set, attr, idx)
    }

    /// Read a 2D vector particle attribute by persistent `FNiagaraID`.
    pub fn read_vector2(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<[f32; 2]> {
        let idx = self.get_particle_index(data_set, id);
        self.read_vector2_by_index(data_set, attr, idx)
    }

    /// Read a 3D vector particle attribute by persistent `FNiagaraID`.
    pub fn read_vector3(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<[f32; 3]> {
        let idx = self.get_particle_index(data_set, id);
        self.read_vector3_by_index(data_set, attr, idx)
    }

    /// Read a 4D vector particle attribute by persistent `FNiagaraID`.
    pub fn read_vector4(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<[f32; 4]> {
        let idx = self.get_particle_index(data_set, id);
        self.read_vector4_by_index(data_set, attr, idx)
    }

    /// Read an RGBA linear color particle attribute by persistent `FNiagaraID`.
    pub fn read_color(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<[f32; 4]> {
        let idx = self.get_particle_index(data_set, id);
        self.read_color_by_index(data_set, attr, idx)
    }

    /// Read a 3D position attribute by persistent `FNiagaraID`.
    pub fn read_position(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<[f32; 3]> {
        let idx = self.get_particle_index(data_set, id);
        self.read_position_by_index(data_set, attr, idx)
    }

    /// Read a quaternion attribute by persistent `FNiagaraID`.
    pub fn read_quat(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<[f32; 4]> {
        let idx = self.get_particle_index(data_set, id);
        self.read_quat_by_index(data_set, attr, idx)
    }

    /// Read a `FNiagaraID` attribute by persistent `FNiagaraID`.
    pub fn read_id(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        id: FNiagaraID,
    ) -> Option<FNiagaraID> {
        let idx = self.get_particle_index(data_set, id);
        self.read_id_by_index(data_set, attr, idx)
    }

    /// Read an `i32` attribute by direct particle index.
    pub fn read_int_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<i32> {
        let (buf, idx) = checked_buffer_index(data_set, index)?;
        let mut acc = FNiagaraDataSetAccessorInt32::<i32>::default();
        acc.init(Some(data_set.get_compiled_data()), attr);
        acc.get_reader(Some(buf)).get(idx)
    }

    /// Read a `bool` attribute by direct particle index.
    pub fn read_bool_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<bool> {
        let (buf, idx) = checked_buffer_index(data_set, index)?;
        let mut acc = FNiagaraDataSetAccessorInt32::<bool>::default();
        acc.init(Some(data_set.get_compiled_data()), attr);
        acc.get_reader(Some(buf)).get(idx)
    }

    /// Read an `f32` attribute (float or half) by direct particle index.
    pub fn read_float_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<f32> {
        let (buf, idx) = checked_buffer_index(data_set, index)?;
        let mut acc = FNiagaraDataSetAccessor::<f32>::default();
        acc.init(Some(data_set.get_compiled_data()), attr);
        acc.get_reader(Some(buf)).get(idx)
    }

    /// Read a 2D vector attribute (float or half) by direct particle index.
    pub fn read_vector2_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<[f32; 2]> {
        let (buf, idx) = checked_buffer_index(data_set, index)?;
        let mut acc = FNiagaraDataSetAccessor::<[f32; 2]>::default();
        acc.init(Some(data_set.get_compiled_data()), attr);
        acc.get_reader(Some(buf)).get(idx)
    }

    /// Read a 3D vector attribute (float or half) by direct particle index.
    pub fn read_vector3_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<[f32; 3]> {
        let (buf, idx) = checked_buffer_index(data_set, index)?;
        let mut acc = FNiagaraDataSetAccessor::<[f32; 3]>::default();
        acc.init(Some(data_set.get_compiled_data()), attr);
        acc.get_reader(Some(buf)).get(idx)
    }

    /// Read a 4D vector attribute (float or half) by direct particle index.
    pub fn read_vector4_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<[f32; 4]> {
        let (buf, idx) = checked_buffer_index(data_set, index)?;
        let mut acc = FNiagaraDataSetAccessor::<[f32; 4]>::default();
        acc.init(Some(data_set.get_compiled_data()), attr);
        acc.get_reader(Some(buf)).get(idx)
    }

    /// Read an RGBA linear color attribute by direct particle index.
    pub fn read_color_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<[f32; 4]> {
        self.read_vector4_by_index(data_set, attr, index)
    }

    /// Read a 3D position attribute by direct particle index.
    pub fn read_position_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<[f32; 3]> {
        self.read_vector3_by_index(data_set, attr, index)
    }

    /// Read a quaternion attribute by direct particle index.
    pub fn read_quat_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<[f32; 4]> {
        self.read_vector4_by_index(data_set, attr, index)
    }

    /// Read a `FNiagaraID` attribute by direct particle index.
    pub fn read_id_by_index(
        &self,
        data_set: &FNiagaraDataSet,
        attr: &str,
        index: i32,
    ) -> Option<FNiagaraID> {
        let (buf, idx) = checked_buffer_index(data_set, index)?;
        let mut acc = FNiagaraDataSetAccessorInt32::<[i32; 2]>::default();
        acc.init(Some(data_set.get_compiled_data()), attr);
        acc.get_reader(Some(buf)).get(idx).map(|pair| FNiagaraID {
            index: pair[0],
            acquire_tag: pair[1],
        })
    }

    /// Return whether `owner_emitter` reads attributes from `provider_emitter`.
    pub fn has_internal_attribute_reads(
        &self,
        owner_emitter: &str,
        provider_emitter: &str,
    ) -> bool {
        match self.emitter_binding.binding_mode {
            ENiagaraDataInterfaceEmitterBindingMode::SelfEmitter => {
                owner_emitter == provider_emitter
            }
            ENiagaraDataInterfaceEmitterBindingMode::Other => {
                self.emitter_binding.emitter_name == provider_emitter
            }
        }
    }
}

fn checked_buffer_index(
    data_set: &FNiagaraDataSet,
    index: i32,
) -> Option<(&FNiagaraDataBuffer, usize)> {
    if index < 0 {
        return None;
    }
    let buf = data_set.get_current_data()?;
    let idx = index as usize;
    (idx < buf.get_num_instances() as usize).then_some((buf, idx))
}

fn resolve_id_to_index(
    data_set: &FNiagaraDataSet,
    buf: &FNiagaraDataBuffer,
    id: FNiagaraID,
) -> Option<i32> {
    if id.index < 0 {
        return None;
    }
    let particle_index = *buf.get_id_table().get(id.index as usize)?;
    if particle_index < 0 || (particle_index as u32) >= buf.get_num_instances() {
        return None;
    }
    let mut acc = FNiagaraDataSetAccessorInt32::<[i32; 2]>::default();
    acc.init(Some(data_set.get_compiled_data()), "ID");
    let reader = acc.get_reader(Some(buf));
    if let Some(stored) = reader.get(particle_index as usize)
        && stored[1] != id.acquire_tag
    {
        return None;
    }
    Some(particle_index)
}
