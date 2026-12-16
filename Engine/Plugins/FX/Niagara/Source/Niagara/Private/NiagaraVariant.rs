/// Active storage mode matching UE `ENiagaraVariantMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ENiagaraVariantMode {
    #[default]
    None = 0,
    Object = 1,
    DataInterface = 2,
    Bytes = 3,
}

/// Type descriptor subset inspected by `FNiagaraVariant` validation helpers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVariantTypeSpec {
    pub type_name: String,
    pub byte_size: usize,
    pub is_static: bool,
    pub is_data_interface: bool,
    pub is_uobject: bool,
    pub is_index_wildcard: bool,
    pub class_name: String,
}

impl FNiagaraVariantTypeSpec {
    /// Return a copy with `is_static` cleared matching `RemoveStaticDef`.
    pub fn remove_static(&self) -> Self {
        let mut copy = self.clone();
        copy.is_static = false;
        copy
    }

    /// Return true when type has a non-empty name matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.type_name.is_empty()
    }
}

/// Tagged union storing bytes, object ID, or DI reference matching UE `FNiagaraVariant`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVariant {
    pub object_id: Option<u64>,
    pub object_class: String,
    pub data_interface_id: Option<u64>,
    pub data_interface_class: String,
    pub bytes: Vec<u8>,
    pub current_mode: ENiagaraVariantMode,
}

impl FNiagaraVariant {
    /// Construct a variant holding a UObject handle (`FNiagaraVariant(TObjectPtr<UObject>)`).
    pub fn from_object(object_id: Option<u64>, object_class: impl Into<String>) -> Self {
        Self {
            object_id,
            object_class: object_class.into(),
            data_interface_id: None,
            data_interface_class: String::new(),
            bytes: Vec::new(),
            current_mode: ENiagaraVariantMode::Object,
        }
    }

    /// Construct a variant holding a data interface (`FNiagaraVariant(UNiagaraDataInterface*)`).
    pub fn from_data_interface(
        data_interface_id: Option<u64>,
        data_interface_class: impl Into<String>,
    ) -> Self {
        Self {
            object_id: None,
            object_class: String::new(),
            data_interface_id,
            data_interface_class: data_interface_class.into(),
            bytes: Vec::new(),
            current_mode: ENiagaraVariantMode::DataInterface,
        }
    }

    /// Construct a variant holding raw value bytes (`FNiagaraVariant(const TArray<uint8>&)`).
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self {
            object_id: None,
            object_class: String::new(),
            data_interface_id: None,
            data_interface_class: String::new(),
            bytes,
            current_mode: ENiagaraVariantMode::Bytes,
        }
    }

    /// Promote a 12-byte `FNiagaraPosition` to 24-byte `FVector` for authored parameters (`CopyForAuthoredParameter`).
    pub fn copy_for_authored_parameter(type_spec: &FNiagaraVariantTypeSpec, value: &Self) -> Self {
        let mut out = value.clone();
        if type_spec.type_name == "NiagaraPosition"
            && let Some(pos) = value.try_get_position()
        {
            let mut vec_bytes = Vec::with_capacity(24);
            for c in pos {
                vec_bytes.extend_from_slice(&c.to_le_bytes());
            }
            out.set_bytes(&vec_bytes);
        }
        out
    }

    /// Return whether variant mode and byte size match `type_spec` (`IsValid`).
    pub fn is_valid(&self, type_spec: &FNiagaraVariantTypeSpec) -> bool {
        if type_spec.is_data_interface {
            self.current_mode == ENiagaraVariantMode::DataInterface
        } else if type_spec.is_uobject {
            self.current_mode == ENiagaraVariantMode::Object
        } else {
            self.current_mode == ENiagaraVariantMode::Bytes
                && self.bytes.len() == type_spec.byte_size
        }
    }

    /// Return whether variant is a valid non-static literal value (`IsValidLiteral`).
    pub fn is_valid_literal(&self, type_spec: &FNiagaraVariantTypeSpec) -> bool {
        if !type_spec.is_valid()
            || type_spec.is_static
            || type_spec.is_index_wildcard
            || type_spec.type_name == "GenericNumeric"
            || type_spec.type_name == "ParameterMap"
        {
            return false;
        }
        if type_spec.is_data_interface {
            return self.current_mode == ENiagaraVariantMode::DataInterface
                && self.data_interface_id.is_some()
                && self.data_interface_class == type_spec.class_name;
        }
        if type_spec.is_uobject {
            return self.current_mode == ENiagaraVariantMode::Object
                && (self.object_id.is_none() || self.object_class == type_spec.class_name);
        }
        self.current_mode == ENiagaraVariantMode::Bytes
            && type_spec.byte_size > 0
            && self.bytes.len() == type_spec.byte_size
    }

    /// Return whether variant is a valid parameter value including Position/Vector interchange (`IsValidParameterValue`).
    pub fn is_valid_parameter_value(&self, type_spec: &FNiagaraVariantTypeSpec) -> bool {
        if self.is_valid_literal(&type_spec.remove_static()) {
            return true;
        }
        if type_spec.type_name == "NiagaraPosition" {
            return self.current_mode == ENiagaraVariantMode::Bytes && self.bytes.len() == 24;
        }
        false
    }

    /// Extract a 3D double position from either 12-byte `FVector3f` or 24-byte `FVector` (`TryGetPosition`).
    pub fn try_get_position(&self) -> Option<[f64; 3]> {
        if self.current_mode != ENiagaraVariantMode::Bytes {
            return None;
        }
        if self.bytes.len() == 12 {
            let x =
                f32::from_le_bytes([self.bytes[0], self.bytes[1], self.bytes[2], self.bytes[3]]);
            let y =
                f32::from_le_bytes([self.bytes[4], self.bytes[5], self.bytes[6], self.bytes[7]]);
            let z =
                f32::from_le_bytes([self.bytes[8], self.bytes[9], self.bytes[10], self.bytes[11]]);
            return Some([f64::from(x), f64::from(y), f64::from(z)]);
        }
        if self.bytes.len() == 24 {
            let x = f64::from_le_bytes([
                self.bytes[0],
                self.bytes[1],
                self.bytes[2],
                self.bytes[3],
                self.bytes[4],
                self.bytes[5],
                self.bytes[6],
                self.bytes[7],
            ]);
            let y = f64::from_le_bytes([
                self.bytes[8],
                self.bytes[9],
                self.bytes[10],
                self.bytes[11],
                self.bytes[12],
                self.bytes[13],
                self.bytes[14],
                self.bytes[15],
            ]);
            let z = f64::from_le_bytes([
                self.bytes[16],
                self.bytes[17],
                self.bytes[18],
                self.bytes[19],
                self.bytes[20],
                self.bytes[21],
                self.bytes[22],
                self.bytes[23],
            ]);
            return Some([x, y, z]);
        }
        None
    }

    /// Reset variant to `None` mode clearing all fields (`Reset`).
    pub fn reset(&mut self) {
        self.current_mode = ENiagaraVariantMode::None;
        self.bytes.clear();
        self.object_id = None;
        self.object_class.clear();
        self.data_interface_id = None;
        self.data_interface_class.clear();
    }

    /// Allocate `count` zeroed bytes and set mode to `Bytes` (`AllocateBytes`).
    pub fn allocate_bytes(&mut self, count: usize) {
        self.bytes.clear();
        self.bytes.resize(count, 0);
        self.current_mode = ENiagaraVariantMode::Bytes;
    }

    /// Copy `in_bytes` into variant storage (`SetBytes`).
    pub fn set_bytes(&mut self, in_bytes: &[u8]) {
        self.current_mode = ENiagaraVariantMode::Bytes;
        self.bytes.clear();
        self.bytes.extend_from_slice(in_bytes);
    }

    /// Compute a deterministic compile hash matching `AppendCompileHash`.
    pub fn compute_compile_hash(&self) -> u64 {
        let mut h: u64 = 14_695_981_039_346_656_037;
        for b in self.object_class.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(1_099_511_628_211);
        }
        for b in self.data_interface_class.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(1_099_511_628_211);
        }
        for &b in &self.bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(1_099_511_628_211);
        }
        h ^= u64::from(self.current_mode as u8);
        h.wrapping_mul(1_099_511_628_211)
    }
}
