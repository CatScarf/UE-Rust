/// Data channel variable type rules matching UE `FNiagaraDataChannelVariable`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataChannelVariableImpl {
    pub name: String,
    pub type_name: String,
}

impl FNiagaraDataChannelVariableImpl {
    /// Fix up serialized SWC types into LWC data-channel types on load (`Serialize`).
    pub fn fixup_loaded_type(&mut self) {
        self.type_name = Self::to_data_channel_type(&self.type_name).to_string();
    }

    /// Return whether `type_name` is permitted inside a Niagara Data Channel (`IsAllowedType`).
    pub fn is_allowed_type(type_name: &str, is_data_interface: bool, is_uclass: bool) -> bool {
        !(is_data_interface
            || is_uclass
            || matches!(
                type_name,
                "NiagaraParameterMap" | "NiagaraNumeric" | "Half" | "Matrix4"
            ))
    }

    /// Promote SWC simulation types to LWC data-channel types (`ToDataChannelType`).
    pub fn to_data_channel_type(type_name: &str) -> &str {
        match type_name {
            "Vec3" | "Vector3f" => "FVector",
            "Float" => "Double",
            "Quat" | "Quat4f" => "FQuat",
            "Vec2" | "Vector2f" => "FVector2D",
            "Vec4" | "Vector4f" => "FVector4",
            other => other,
        }
    }
}
