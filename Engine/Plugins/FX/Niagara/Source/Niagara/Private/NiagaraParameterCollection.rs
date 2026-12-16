use hashbrown::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// Typed parameter value stored in a Niagara Parameter Collection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ENiagaraParameterValue {
    Bool(bool),
    Int(i32),
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Quat([f32; 4]),
    Color([f32; 4]),
}

/// Named parameter declaration in a `UNiagaraParameterCollection`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraCollectionVariable {
    pub name: String,
    pub value: ENiagaraParameterValue,
}

/// Global Niagara parameter collection asset matching `UNiagaraParameterCollection`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraParameterCollection {
    namespace: String,
    full_namespace: String,
    parameters: Vec<FNiagaraCollectionVariable>,
    compile_id: [u32; 4],
    compile_revision: u32,
}

impl Default for UNiagaraParameterCollection {
    /// Construct an empty parameter collection in the `Default` namespace.
    fn default() -> Self {
        Self::new("Default")
    }
}

impl UNiagaraParameterCollection {
    /// Construct a new parameter collection under `NPC.<namespace>.`.
    pub fn new(namespace: impl Into<String>) -> Self {
        let ns = namespace.into();
        let full = build_full_namespace(&ns);
        Self {
            namespace: ns,
            full_namespace: full,
            parameters: Vec::new(),
            compile_id: [1, 0, 0, 0],
            compile_revision: 1,
        }
    }

    /// Return the short collection namespace.
    pub fn get_namespace(&self) -> &str {
        &self.namespace
    }

    /// Return the full `NPC.<namespace>.` prefix.
    pub fn get_full_namespace(&self) -> &str {
        &self.full_namespace
    }

    /// Return the current compile identifier bumped whenever schema changes.
    pub fn get_compile_id(&self) -> [u32; 4] {
        self.compile_id
    }

    /// Bump the compile identifier to signal script recompilation.
    pub fn refresh_compile_id(&mut self) {
        self.compile_revision = self.compile_revision.wrapping_add(1);
        self.compile_id[0] = self.compile_revision;
    }

    /// Prefix `friendly_name` with `NPC.<namespace>.` unless already prefixed.
    pub fn conditional_add_full_namespace(&self, friendly_name: &str) -> String {
        if friendly_name.starts_with(&self.full_namespace) {
            friendly_name.to_string()
        } else {
            format!("{}{}", self.full_namespace, friendly_name)
        }
    }

    /// Strip `NPC.<namespace>.` from a collection parameter name to recover its UI name.
    pub fn friendly_name_from_parameter_name(&self, param_name: &str) -> String {
        param_name
            .strip_prefix(&self.full_namespace)
            .unwrap_or(param_name)
            .to_string()
    }

    /// Return index of `name` (accepting friendly or full names) in this collection.
    pub fn index_of_parameter(&self, name: &str) -> Option<usize> {
        let full = self.conditional_add_full_namespace(name);
        self.parameters.iter().position(|p| p.name == full)
    }

    /// Add a parameter to the collection, returning its index.
    pub fn add_parameter(&mut self, friendly_name: &str, value: ENiagaraParameterValue) -> usize {
        let full = self.conditional_add_full_namespace(friendly_name);
        if let Some(idx) = self.parameters.iter().position(|p| p.name == full) {
            self.parameters[idx].value = value;
            return idx;
        }
        self.parameters
            .push(FNiagaraCollectionVariable { name: full, value });
        self.refresh_compile_id();
        self.parameters.len() - 1
    }

    /// Remove a parameter by friendly or full name.
    pub fn remove_parameter(&mut self, name: &str) -> bool {
        let full = self.conditional_add_full_namespace(name);
        let before = self.parameters.len();
        self.parameters.retain(|p| p.name != full);
        if self.parameters.len() != before {
            self.refresh_compile_id();
            true
        } else {
            false
        }
    }

    /// Rename an existing parameter while preserving its value and namespace prefix.
    pub fn rename_parameter(&mut self, old_name: &str, new_friendly_name: &str) -> bool {
        let old_full = self.conditional_add_full_namespace(old_name);
        let new_full = self.conditional_add_full_namespace(new_friendly_name);
        if let Some(param) = self.parameters.iter_mut().find(|p| p.name == old_full) {
            param.name = new_full;
            self.refresh_compile_id();
            true
        } else {
            false
        }
    }

    /// Return all parameters declared by this collection.
    pub fn get_parameters(&self) -> &[FNiagaraCollectionVariable] {
        &self.parameters
    }

    /// Update the collection namespace and migrate all parameter names to match.
    pub fn set_namespace(&mut self, new_namespace: impl Into<String>) {
        let new_ns = new_namespace.into();
        let new_full = build_full_namespace(&new_ns);
        for param in &mut self.parameters {
            let friendly = param
                .name
                .strip_prefix(&self.full_namespace)
                .unwrap_or(&param.name)
                .to_string();
            param.name = format!("{new_full}{friendly}");
        }
        self.namespace = new_ns;
        self.full_namespace = new_full;
        self.refresh_compile_id();
    }
}

/// Runtime instance overriding parameters from a `UNiagaraParameterCollection`.
pub struct UNiagaraParameterCollectionInstance {
    collection: Option<Arc<Mutex<UNiagaraParameterCollection>>>,
    storage: HashMap<String, ENiagaraParameterValue>,
    overridden_parameters: HashSet<String>,
    dirty_scalars: Mutex<Vec<(String, f32)>>,
    dirty_vectors: Mutex<Vec<(String, [f32; 4])>>,
}

impl Default for UNiagaraParameterCollectionInstance {
    /// Construct an unbound parameter collection instance.
    fn default() -> Self {
        Self::new(None)
    }
}

impl UNiagaraParameterCollectionInstance {
    /// Construct an instance optionally parented to `collection`.
    pub fn new(collection: Option<Arc<Mutex<UNiagaraParameterCollection>>>) -> Self {
        let mut inst = Self {
            collection,
            storage: HashMap::new(),
            overridden_parameters: HashSet::new(),
            dirty_scalars: Mutex::new(Vec::new()),
            dirty_vectors: Mutex::new(Vec::new()),
        };
        inst.sync_with_collection();
        inst
    }

    /// Bind a new parent collection and synchronize non-overridden defaults.
    pub fn set_parent(&mut self, parent: Option<Arc<Mutex<UNiagaraParameterCollection>>>) {
        self.collection = parent;
        self.sync_with_collection();
    }

    /// Return whether `name` is explicitly overridden on this instance.
    pub fn overrides_parameter(&self, name: &str) -> bool {
        let full = self.resolve_name(name);
        self.overridden_parameters.contains(&full)
    }

    /// Mark or clear the override flag for `name`.
    pub fn set_overrides_parameter(&mut self, name: &str, b_overrides: bool) {
        let full = self.resolve_name(name);
        if b_overrides {
            self.overridden_parameters.insert(full);
        } else {
            self.overridden_parameters.remove(&full);
            self.sync_with_collection();
        }
    }

    /// Pull non-overridden parameter defaults from the parent collection.
    pub fn sync_with_collection(&mut self) {
        let Some(col) = &self.collection else {
            return;
        };
        let guard = col.lock().unwrap_or_else(|p| p.into_inner());
        let valid_names: HashSet<&str> = guard
            .get_parameters()
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        self.storage.retain(|k, _| valid_names.contains(k.as_str()));
        self.overridden_parameters
            .retain(|k| valid_names.contains(k.as_str()));
        for param in guard.get_parameters() {
            if !self.overridden_parameters.contains(&param.name)
                || !self.storage.contains_key(&param.name)
            {
                self.storage.insert(param.name.clone(), param.value);
            }
        }
    }

    /// Queue a scalar update from an external Material Parameter Collection.
    pub fn enqueue_dirty_scalar(&self, name: impl Into<String>, value: f32) {
        self.dirty_scalars
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((name.into(), value));
    }

    /// Queue a color/vector update from an external Material Parameter Collection.
    pub fn enqueue_dirty_vector(&self, name: impl Into<String>, value: [f32; 4]) {
        self.dirty_vectors
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((name.into(), value));
    }

    /// Apply queued external MPC scalar and vector updates on game-thread tick.
    pub fn tick(&mut self) {
        let scalars =
            std::mem::take(&mut *self.dirty_scalars.lock().unwrap_or_else(|p| p.into_inner()));
        let vectors =
            std::mem::take(&mut *self.dirty_vectors.lock().unwrap_or_else(|p| p.into_inner()));
        for (name, val) in scalars {
            self.set_float_parameter(&name, val);
        }
        for (name, val) in vectors {
            self.set_color_parameter(&name, val);
        }
    }

    /// Read a bool parameter value (defaults to false).
    pub fn get_bool_parameter(&self, name: &str) -> bool {
        matches!(
            self.get_value(name),
            Some(ENiagaraParameterValue::Bool(true))
        )
    }

    /// Read an int parameter value (defaults to 0).
    pub fn get_int_parameter(&self, name: &str) -> i32 {
        match self.get_value(name) {
            Some(ENiagaraParameterValue::Int(v)) => v,
            _ => 0,
        }
    }

    /// Read a float parameter value (defaults to 0.0).
    pub fn get_float_parameter(&self, name: &str) -> f32 {
        match self.get_value(name) {
            Some(ENiagaraParameterValue::Float(v)) => v,
            _ => 0.0,
        }
    }

    /// Read a 2D vector parameter value (defaults to `[0.0, 0.0]`).
    pub fn get_vector2d_parameter(&self, name: &str) -> [f32; 2] {
        match self.get_value(name) {
            Some(ENiagaraParameterValue::Vec2(v)) => v,
            _ => [0.0; 2],
        }
    }

    /// Read a 3D vector parameter value (defaults to `[0.0; 3]`).
    pub fn get_vector_parameter(&self, name: &str) -> [f32; 3] {
        match self.get_value(name) {
            Some(ENiagaraParameterValue::Vec3(v)) => v,
            _ => [0.0; 3],
        }
    }

    /// Read a 4D vector parameter value (defaults to `[0.0; 4]`).
    pub fn get_vector4_parameter(&self, name: &str) -> [f32; 4] {
        match self.get_value(name) {
            Some(ENiagaraParameterValue::Vec4(v)) => v,
            _ => [0.0; 4],
        }
    }

    /// Read a quaternion parameter value (defaults to identity `[0, 0, 0, 1]`).
    pub fn get_quat_parameter(&self, name: &str) -> [f32; 4] {
        match self.get_value(name) {
            Some(ENiagaraParameterValue::Quat(v)) => v,
            _ => [0.0, 0.0, 0.0, 1.0],
        }
    }

    /// Read a linear color parameter value (defaults to `[0.0; 4]`).
    pub fn get_color_parameter(&self, name: &str) -> [f32; 4] {
        match self.get_value(name) {
            Some(ENiagaraParameterValue::Color(v)) => v,
            _ => [0.0; 4],
        }
    }

    /// Override a bool parameter value on this instance.
    pub fn set_bool_parameter(&mut self, name: &str, value: bool) {
        self.set_value(name, ENiagaraParameterValue::Bool(value));
    }

    /// Override an int parameter value on this instance.
    pub fn set_int_parameter(&mut self, name: &str, value: i32) {
        self.set_value(name, ENiagaraParameterValue::Int(value));
    }

    /// Override a float parameter value on this instance.
    pub fn set_float_parameter(&mut self, name: &str, value: f32) {
        self.set_value(name, ENiagaraParameterValue::Float(value));
    }

    /// Override a 2D vector parameter value on this instance.
    pub fn set_vector2d_parameter(&mut self, name: &str, value: [f32; 2]) {
        self.set_value(name, ENiagaraParameterValue::Vec2(value));
    }

    /// Override a 3D vector parameter value on this instance.
    pub fn set_vector_parameter(&mut self, name: &str, value: [f32; 3]) {
        self.set_value(name, ENiagaraParameterValue::Vec3(value));
    }

    /// Override a 4D vector parameter value on this instance.
    pub fn set_vector4_parameter(&mut self, name: &str, value: [f32; 4]) {
        self.set_value(name, ENiagaraParameterValue::Vec4(value));
    }

    /// Override a quaternion parameter value on this instance.
    pub fn set_quat_parameter(&mut self, name: &str, value: [f32; 4]) {
        self.set_value(name, ENiagaraParameterValue::Quat(value));
    }

    /// Override a linear color parameter value on this instance.
    pub fn set_color_parameter(&mut self, name: &str, value: [f32; 4]) {
        self.set_value(name, ENiagaraParameterValue::Color(value));
    }

    fn resolve_name(&self, name: &str) -> String {
        if let Some(col) = &self.collection {
            col.lock()
                .unwrap_or_else(|p| p.into_inner())
                .conditional_add_full_namespace(name)
        } else {
            name.to_string()
        }
    }

    fn get_value(&self, name: &str) -> Option<ENiagaraParameterValue> {
        let full = self.resolve_name(name);
        self.storage.get(&full).copied()
    }

    fn set_value(&mut self, name: &str, value: ENiagaraParameterValue) {
        let full = self.resolve_name(name);
        self.storage.insert(full.clone(), value);
        self.overridden_parameters.insert(full);
    }
}

fn build_full_namespace(namespace: &str) -> String {
    format!("NPC.{namespace}.")
}
