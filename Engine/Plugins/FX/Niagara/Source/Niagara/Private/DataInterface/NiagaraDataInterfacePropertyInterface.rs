use hashbrown::HashMap;

use crate::compiled_data::FNiagaraVariableBase;
use crate::niagara_component::FNiagaraUserParameterValue;

/// Data interface reading typed properties from an external property interface descriptor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfacePropertyInterface {
    pub interface_name: String,
    pub interface_path: String,
    pub interface_package: String,
    pub exposed_variables: Vec<FNiagaraVariableBase>,
}

/// Per-instance runtime property snapshot synchronized on pre-simulate tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIPropertyInterfaceInstanceData {
    pub interface_name: String,
    pub b_valid: bool,
    values: HashMap<String, FNiagaraUserParameterValue>,
    tick_generation: u64,
}

impl UNiagaraDataInterfacePropertyInterface {
    /// Return true when interface name, path, and package are all populated.
    pub fn has_valid_reference(&self) -> bool {
        !self.interface_name.is_empty()
            && !self.interface_path.is_empty()
            && !self.interface_package.is_empty()
    }

    /// Initialize per-instance property reader storage from this interface descriptor.
    pub fn init_per_instance_data(&self) -> FNDIPropertyInterfaceInstanceData {
        FNDIPropertyInterfaceInstanceData {
            interface_name: self.interface_name.clone(),
            b_valid: self.has_valid_reference(),
            values: HashMap::new(),
            tick_generation: 0,
        }
    }

    /// Return the list of variables referenced by scripts bound to this property interface.
    pub fn find_used_variables(&self) -> &[FNiagaraVariableBase] {
        &self.exposed_variables
    }
}

impl FNDIPropertyInterfaceInstanceData {
    /// Update a bound property value from the source object during pre-simulate tick.
    pub fn set_property(&mut self, name: impl Into<String>, value: FNiagaraUserParameterValue) {
        self.values.insert(name.into(), value);
    }

    /// Advance the pre-simulate tick generation for this instance snapshot.
    pub fn per_instance_tick(&mut self) -> bool {
        if !self.b_valid {
            return false;
        }
        self.tick_generation = self.tick_generation.saturating_add(1);
        true
    }

    /// Read a scalar float property, returning `(success, value)`.
    pub fn read_float(&self, name: &str) -> (bool, f32) {
        match self.values.get(name) {
            Some(FNiagaraUserParameterValue::Float(v)) => (true, *v),
            _ => (false, 0.0),
        }
    }

    /// Read an integer property, returning `(success, value)`.
    pub fn read_int(&self, name: &str) -> (bool, i32) {
        match self.values.get(name) {
            Some(FNiagaraUserParameterValue::Int(v)) => (true, *v),
            _ => (false, 0),
        }
    }

    /// Read a boolean property, returning `(success, value)`.
    pub fn read_bool(&self, name: &str) -> (bool, bool) {
        match self.values.get(name) {
            Some(FNiagaraUserParameterValue::Bool(v)) => (true, *v),
            _ => (false, false),
        }
    }

    /// Read a 3D vector property, returning `(success, value)`.
    pub fn read_vec3(&self, name: &str) -> (bool, [f32; 3]) {
        match self.values.get(name) {
            Some(FNiagaraUserParameterValue::Vec3(v)) => (true, *v),
            _ => (false, [0.0; 3]),
        }
    }

    /// Read a linear RGBA color property, returning `(success, value)`.
    pub fn read_color(&self, name: &str) -> (bool, [f32; 4]) {
        match self.values.get(name) {
            Some(FNiagaraUserParameterValue::Color(v)) => (true, *v),
            _ => (false, [0.0; 4]),
        }
    }

    /// Return the number of pre-simulate ticks processed by this instance.
    pub fn tick_generation(&self) -> u64 {
        self.tick_generation
    }
}
