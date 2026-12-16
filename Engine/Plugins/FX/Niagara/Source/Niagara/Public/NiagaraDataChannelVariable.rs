/// Niagara type categories relevant to data channel variables.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FNiagaraTypeDefinition {
    #[default]
    Float,
    Vec2,
    Vec3,
    Vec4,
    Quat,
    Double,
    Vector,
    Vector2D,
    Vector4,
    Half,
    Matrix4,
    ParameterMap,
    GenericNumeric,
    DataInterface,
    Class,
    Other,
}

/// Data-channel variable with serialized type fixup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataChannelVariable {
    pub type_definition: FNiagaraTypeDefinition,
    pub version: u64,
}

impl FNiagaraDataChannelVariable {
    /// Convert a serialized variable type to its data-channel form.
    pub fn to_data_channel_type(in_type: FNiagaraTypeDefinition) -> FNiagaraTypeDefinition {
        match in_type {
            FNiagaraTypeDefinition::Vec3 => FNiagaraTypeDefinition::Vector,
            FNiagaraTypeDefinition::Float => FNiagaraTypeDefinition::Double,
            FNiagaraTypeDefinition::Quat => FNiagaraTypeDefinition::Quat,
            FNiagaraTypeDefinition::Vec2 => FNiagaraTypeDefinition::Vector2D,
            FNiagaraTypeDefinition::Vec4 => FNiagaraTypeDefinition::Vector4,
            other => other,
        }
    }

    /// Return whether a type is allowed in a data channel variable.
    pub fn is_allowed_type(in_type: FNiagaraTypeDefinition) -> bool {
        !matches!(
            in_type,
            FNiagaraTypeDefinition::DataInterface
                | FNiagaraTypeDefinition::Class
                | FNiagaraTypeDefinition::ParameterMap
                | FNiagaraTypeDefinition::GenericNumeric
                | FNiagaraTypeDefinition::Half
                | FNiagaraTypeDefinition::Matrix4
        )
    }

    /// Apply the load-time data-channel type conversion.
    pub fn fix_up_loaded_type(&mut self) {
        self.type_definition = Self::to_data_channel_type(self.type_definition);
    }
}
