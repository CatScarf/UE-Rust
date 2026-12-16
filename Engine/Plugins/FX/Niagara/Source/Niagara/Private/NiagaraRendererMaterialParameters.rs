use hashbrown::HashMap;

/// Map of named material parameter values evaluated for a renderer instance.
pub type FNiagaraMaterialParamMap = HashMap<String, FNiagaraMaterialParamValue>;

/// Supported material parameter kinds matching UE `EMaterialParameterType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EMaterialParameterKind {
    #[default]
    None,
    Scalar,
    Vector,
    DoubleVector,
    Texture,
    StaticSwitch,
}

/// Inline or resolved parameter value applied to a MaterialInstanceDynamic / MaterialInstanceConstant.
#[derive(Clone, Debug, PartialEq)]
pub enum FNiagaraMaterialParamValue {
    Scalar(f32),
    Vector([f32; 4]),
    DoubleVector([f64; 4]),
    Texture(String),
    StaticSwitch(bool),
}

impl FNiagaraMaterialParamValue {
    /// Return the material parameter kind corresponding to this value.
    pub fn kind(&self) -> EMaterialParameterKind {
        match self {
            Self::Scalar(_) => EMaterialParameterKind::Scalar,
            Self::Vector(_) => EMaterialParameterKind::Vector,
            Self::DoubleVector(_) => EMaterialParameterKind::DoubleVector,
            Self::Texture(_) => EMaterialParameterKind::Texture,
            Self::StaticSwitch(_) => EMaterialParameterKind::StaticSwitch,
        }
    }
}

/// Single material parameter override (either bound to a Niagara parameter or inline constant).
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraRendererMaterialParameter {
    pub material_parameter_name: String,
    pub exposed_variable_name: String,
    pub bound_parameter_name: Option<String>,
    pub inline_value: FNiagaraMaterialParamValue,
}

impl FNiagaraRendererMaterialParameter {
    /// Return whether this parameter overrides a static switch (requiring a MIC).
    pub fn is_static_switch(&self) -> bool {
        matches!(
            self.inline_value,
            FNiagaraMaterialParamValue::StaticSwitch(_)
        )
    }

    /// Return whether this parameter is dynamically bound to a Niagara parameter store variable.
    pub fn is_bound(&self) -> bool {
        self.bound_parameter_name
            .as_ref()
            .is_some_and(|n| !n.is_empty())
    }

    /// Return the material parameter kind targeted by this entry.
    pub fn get_material_parameter_type(&self) -> EMaterialParameterKind {
        self.inline_value.kind()
    }
}

/// Collection of constant and bound material parameter overrides (`FNiagaraRendererMaterialParameters`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraRendererMaterialParameters {
    pub parameters: Vec<FNiagaraRendererMaterialParameter>,
    bound_parameters_hash: u64,
}

impl FNiagaraRendererMaterialParameters {
    /// Find the last parameter matching `material_parameter_name` or append a new one.
    pub fn find_or_add_parameter(
        &mut self,
        material_parameter_name: &str,
        default_value: FNiagaraMaterialParamValue,
    ) -> &mut FNiagaraRendererMaterialParameter {
        if let Some(pos) = self
            .parameters
            .iter()
            .rposition(|p| p.material_parameter_name == material_parameter_name)
        {
            return &mut self.parameters[pos];
        }
        self.parameters.push(FNiagaraRendererMaterialParameter {
            material_parameter_name: material_parameter_name.to_string(),
            exposed_variable_name: String::new(),
            bound_parameter_name: None,
            inline_value: default_value,
        });
        let last = self.parameters.len() - 1;
        &mut self.parameters[last]
    }

    /// Find or append a parameter and clear any binding so its inline constant is applied.
    pub fn find_or_add_constant(
        &mut self,
        material_parameter_name: &str,
        value: FNiagaraMaterialParamValue,
    ) -> &mut FNiagaraRendererMaterialParameter {
        let param = self.find_or_add_parameter(material_parameter_name, value.clone());
        param.bound_parameter_name = None;
        param.inline_value = value;
        param
    }

    /// Return whether any parameter requires creating a MaterialInstanceDynamic (MID).
    pub fn has_any_bindings(&self) -> bool {
        self.parameters.iter().any(|p| {
            if p.is_static_switch() {
                return false;
            }
            if p.get_material_parameter_type() == EMaterialParameterKind::DoubleVector {
                return p.is_bound();
            }
            true
        })
    }

    /// Return whether any parameter is a static switch requiring a MaterialInstanceConstant (MIC).
    pub fn has_any_static_switches(&self) -> bool {
        self.parameters
            .iter()
            .any(FNiagaraRendererMaterialParameter::is_static_switch)
    }

    /// Recompute hash over bound parameter names; returns `true` when bindings changed since last call.
    pub fn update_bound_parameters_hash(&mut self) -> bool {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for p in &self.parameters {
            if let Some(bound) = &p.bound_parameter_name {
                for b in p.material_parameter_name.as_bytes() {
                    h ^= u64::from(*b);
                    h = h.wrapping_mul(0x0100_0000_01b3);
                }
                for b in bound.as_bytes() {
                    h ^= u64::from(*b);
                    h = h.wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
        let changed = h != self.bound_parameters_hash;
        self.bound_parameters_hash = h;
        changed
    }

    /// Resolve all non-static material overrides against `live_store`, letting later duplicates win.
    pub fn evaluate_dynamic_overrides(
        &self,
        live_store: &HashMap<String, FNiagaraMaterialParamValue>,
    ) -> HashMap<String, FNiagaraMaterialParamValue> {
        let mut resolved = HashMap::new();
        for p in &self.parameters {
            if p.is_static_switch() {
                continue;
            }
            let val = if let Some(bound_name) = &p.bound_parameter_name {
                live_store
                    .get(bound_name)
                    .cloned()
                    .unwrap_or_else(|| p.inline_value.clone())
            } else if p.get_material_parameter_type() == EMaterialParameterKind::DoubleVector {
                continue;
            } else {
                p.inline_value.clone()
            };
            resolved.insert(p.material_parameter_name.clone(), val);
        }
        resolved
    }
}
