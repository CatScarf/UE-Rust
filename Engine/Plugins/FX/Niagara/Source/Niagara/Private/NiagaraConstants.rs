use std::sync::OnceLock;

use hashbrown::HashMap;

/// Parameter-map prefix constants matching UE `NiagaraConstants.h`.
pub const PARAM_MAP_NPC_STR: &str = "NPC.";
pub const PARAM_MAP_ENGINE_STR: &str = "Engine.";
pub const PARAM_MAP_ENGINE_OWNER_STR: &str = "Engine.Owner.";
pub const PARAM_MAP_ENGINE_SYSTEM_STR: &str = "Engine.System.";
pub const PARAM_MAP_ENGINE_EMITTER_STR: &str = "Engine.Emitter.";
pub const PARAM_MAP_LOCAL_MODULE_STR: &str = "Local.Module.";
pub const PARAM_MAP_OUTPUT_MODULE_STR: &str = "Output.Module.";
pub const PARAM_MAP_USER_STR: &str = "User.";
pub const PARAM_MAP_SYSTEM_STR: &str = "System.";
pub const PARAM_MAP_EMITTER_STR: &str = "Emitter.";
pub const PARAM_MAP_MODULE_STR: &str = "Module.";
pub const PARAM_MAP_ATTRIBUTE_STR: &str = "Particles.";
pub const PARAM_MAP_INITIAL_STR: &str = "Initial.";
pub const PARAM_MAP_RAPID_ITERATION_STR: &str = "Constants.";
pub const PARAM_MAP_INDICES_STR: &str = "Array.";
pub const PARAM_MAP_SCRIPT_PERSISTENT_STR: &str = "ScriptPersistent.";
pub const PARAM_MAP_SCRIPT_TRANSIENT_STR: &str = "ScriptTransient.";
pub const PARAM_MAP_LOCAL_STR: &str = "Local.";
pub const PARAM_MAP_OUTPUT_STR: &str = "Output.";
pub const PARAM_MAP_TRANSIENT_STR: &str = "Transient.";

/// Reserved namespace string identifiers matching UE `FNiagaraConstants`.
pub const ASSIGNMENT_NODE_PREFIX_STRING: &str = "SetVariables";
pub const ENGINE_NAMESPACE_STRING: &str = "Engine";
pub const EMITTER_NAMESPACE_STRING: &str = "Emitter";
pub const MODULE_NAMESPACE_STRING: &str = "Module";
pub const OUTPUT_NAMESPACE_STRING: &str = "Output";
pub const PARAMETER_COLLECTION_NAMESPACE_STRING: &str = "NPC";
pub const PARTICLE_ATTRIBUTE_NAMESPACE_STRING: &str = "Particles";
pub const RAPID_ITERATION_NAMESPACE_STRING: &str = "Constants";
pub const STACK_CONTEXT_NAMESPACE_STRING: &str = "StackContext";
pub const SYSTEM_NAMESPACE_STRING: &str = "System";
pub const USER_NAMESPACE_STRING: &str = "User";
pub const INTERNAL_NAMESPACE_STRING: &str = "__INTERNAL__";
pub const PREVIOUS_NAMESPACE_STRING: &str = "Previous";

/// Maximum identifier lengths enforced by Niagara compilation and UI.
pub const MAX_CATEGORY_NAME_LENGTH: i32 = 128;
pub const MAX_PARAMETER_LENGTH: i32 = 256;
pub const MAX_SCRIPT_NAME_LENGTH: i32 = 256;

/// Classification of a well-known Niagara constant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraKnownConstantType {
    Attribute,
    #[default]
    Other,
}

/// Canonical variable descriptor registered in `FNiagaraConstants`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FNiagaraConstantVariable {
    pub name: String,
    pub type_name: String,
    pub default_value: String,
    pub description: String,
}

impl FNiagaraConstantVariable {
    /// Construct a constant variable descriptor with name, type, default, and description.
    pub fn new(name: &str, type_name: &str, default_value: &str, description: &str) -> Self {
        Self {
            name: name.to_string(),
            type_name: type_name.to_string(),
            default_value: default_value.to_string(),
            description: description.to_string(),
        }
    }
}

/// Lookup result returned by `FNiagaraConstants::get_known_constant_info`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraKnownConstantInfo<'a> {
    pub constant_var: Option<&'a FNiagaraConstantVariable>,
    pub constant_type: ENiagaraKnownConstantType,
}

/// Static catalog of UE Niagara engine parameters, attributes, and legacy remaps.
pub struct FNiagaraConstants {
    system_parameters: Vec<FNiagaraConstantVariable>,
    translator_parameters: Vec<FNiagaraConstantVariable>,
    switch_parameters: Vec<FNiagaraConstantVariable>,
    old_position_types: Vec<FNiagaraConstantVariable>,
    attributes: Vec<FNiagaraConstantVariable>,
    engine_managed_attributes: Vec<String>,
    updated_system_parameters: HashMap<String, usize>,
    system_param_by_name: HashMap<String, usize>,
    attribute_by_name: HashMap<String, usize>,
}

static GLOBAL_CONSTANTS: OnceLock<FNiagaraConstants> = OnceLock::new();

impl FNiagaraConstants {
    /// Return the lazily initialized process-wide Niagara constant catalog.
    pub fn get() -> &'static Self {
        GLOBAL_CONSTANTS.get_or_init(Self::build_catalog)
    }

    /// Build the full engine parameter, attribute, switch, and rename tables.
    fn build_catalog() -> Self {
        let system_parameters = build_system_parameters();
        let translator_parameters = vec![
            FNiagaraConstantVariable::new("BeginDefaults", "bool", "false", "Defaults marker."),
            FNiagaraConstantVariable::new("CallID", "int32", "0", "Function call ID."),
        ];
        let switch_parameters = build_switch_parameters();
        let old_position_types = build_old_position_types();
        let attributes = build_particle_attributes();
        let engine_managed_attributes = vec![
            "Particles.UniqueID".to_string(),
            "Particles.ID".to_string(),
            "DataInstance.Alive".to_string(),
        ];

        let mut system_param_by_name = HashMap::with_capacity(system_parameters.len());
        for (idx, var) in system_parameters.iter().enumerate() {
            system_param_by_name.insert(var.name.clone(), idx);
        }
        let mut attribute_by_name = HashMap::with_capacity(attributes.len());
        for (idx, var) in attributes.iter().enumerate() {
            attribute_by_name.insert(var.name.clone(), idx);
        }
        let updated_system_parameters = build_legacy_renames(&system_param_by_name);

        Self {
            system_parameters,
            translator_parameters,
            switch_parameters,
            old_position_types,
            attributes,
            engine_managed_attributes,
            updated_system_parameters,
            system_param_by_name,
            attribute_by_name,
        }
    }

    /// Return all built-in engine, system, and emitter parameters.
    pub fn get_engine_constants(&self) -> &[FNiagaraConstantVariable] {
        &self.system_parameters
    }

    /// Return all internal translator parameters.
    pub fn get_translator_constants(&self) -> &[FNiagaraConstantVariable] {
        &self.translator_parameters
    }

    /// Return all built-in static switch constants.
    pub fn get_static_switch_constants(&self) -> &[FNiagaraConstantVariable] {
        &self.switch_parameters
    }

    /// Return legacy Vec3 position variables superseded by `FNiagaraPosition`.
    pub fn get_old_position_type_variables(&self) -> &[FNiagaraConstantVariable] {
        &self.old_position_types
    }

    /// Return all canonical `Particles.*` and `DataInstance.*` attributes.
    pub fn get_common_particle_attributes(&self) -> &[FNiagaraConstantVariable] {
        &self.attributes
    }

    /// Return true when an attribute is managed exclusively by the Niagara engine.
    pub fn is_engine_managed_attribute(&self, name: &str) -> bool {
        self.engine_managed_attributes.iter().any(|n| n == name)
    }

    /// Look up an engine constant by exact variable name.
    pub fn find_engine_constant(&self, name: &str) -> Option<&FNiagaraConstantVariable> {
        self.system_param_by_name
            .get(name)
            .and_then(|&idx| self.system_parameters.get(idx))
    }

    /// Upgrade a legacy system parameter name to its current canonical constant.
    pub fn update_engine_constant(&self, name: &str) -> Option<&FNiagaraConstantVariable> {
        if let Some(found) = self.find_engine_constant(name) {
            return Some(found);
        }
        self.updated_system_parameters
            .get(name)
            .and_then(|&idx| self.system_parameters.get(idx))
    }

    /// Look up a static switch constant by exact name.
    pub fn find_static_switch_constant(&self, name: &str) -> Option<&FNiagaraConstantVariable> {
        self.switch_parameters.iter().find(|v| v.name == name)
    }

    /// Return the description for an engine constant, if present.
    pub fn get_engine_constant_description(&self, name: &str) -> Option<&str> {
        self.find_engine_constant(name)
            .map(|v| v.description.as_str())
    }

    /// Return the default value string for a particle attribute, if present.
    pub fn get_attribute_default_value(&self, name: &str) -> Option<&str> {
        self.attribute_by_name
            .get(name)
            .and_then(|&idx| self.attributes.get(idx))
            .map(|v| v.default_value.as_str())
    }

    /// Return the description for a particle attribute, if present.
    pub fn get_attribute_description(&self, name: &str) -> Option<&str> {
        self.attribute_by_name
            .get(name)
            .and_then(|&idx| self.attributes.get(idx))
            .map(|v| v.description.as_str())
    }

    /// Return true when `name` matches any registered engine constant or particle attribute.
    pub fn is_niagara_constant(&self, name: &str) -> bool {
        self.system_param_by_name.contains_key(name) || self.attribute_by_name.contains_key(name)
    }

    /// Strip `Particles.` or `StackContext.` prefix to produce a particle dataset key.
    pub fn get_attribute_as_particle_dataset_key(name: &str) -> String {
        if let Some(stripped) = name.strip_prefix(PARAM_MAP_ATTRIBUTE_STR) {
            return stripped.to_string();
        }
        if let Some(stripped) = name.strip_prefix("StackContext.") {
            return stripped.to_string();
        }
        name.to_string()
    }

    /// Strip `Emitter.` or `StackContext.` prefix to produce an emitter dataset key.
    pub fn get_attribute_as_emitter_dataset_key(name: &str) -> String {
        if let Some(stripped) = name.strip_prefix(PARAM_MAP_EMITTER_STR) {
            return stripped.to_string();
        }
        if let Some(stripped) = name.strip_prefix("StackContext.") {
            return stripped.to_string();
        }
        name.to_string()
    }

    /// Look up a known constant by exact or partial suffix match.
    pub fn get_known_constant(
        &self,
        name: &str,
        b_allow_partial_name_match: bool,
    ) -> Option<&FNiagaraConstantVariable> {
        self.get_known_constant_info(name, b_allow_partial_name_match)
            .constant_var
    }

    /// Look up a known constant and classify whether it is a particle attribute or engine constant.
    pub fn get_known_constant_info(
        &self,
        name: &str,
        b_allow_partial_name_match: bool,
    ) -> FNiagaraKnownConstantInfo<'_> {
        if !b_allow_partial_name_match {
            if let Some(found) = self.find_engine_constant(name) {
                return FNiagaraKnownConstantInfo {
                    constant_var: Some(found),
                    constant_type: ENiagaraKnownConstantType::Other,
                };
            }
            if let Some(found) = self
                .attribute_by_name
                .get(name)
                .and_then(|&idx| self.attributes.get(idx))
            {
                return FNiagaraKnownConstantInfo {
                    constant_var: Some(found),
                    constant_type: ENiagaraKnownConstantType::Attribute,
                };
            }
            return FNiagaraKnownConstantInfo {
                constant_var: None,
                constant_type: ENiagaraKnownConstantType::Other,
            };
        }

        if let Some(found) = search_partial_name(&self.system_parameters, name) {
            return FNiagaraKnownConstantInfo {
                constant_var: Some(found),
                constant_type: ENiagaraKnownConstantType::Other,
            };
        }
        if let Some(found) = search_partial_name(&self.attributes, name) {
            return FNiagaraKnownConstantInfo {
                constant_var: Some(found),
                constant_type: ENiagaraKnownConstantType::Attribute,
            };
        }
        FNiagaraKnownConstantInfo {
            constant_var: None,
            constant_type: ENiagaraKnownConstantType::Other,
        }
    }
}

/// Perform UE-compatible exact-or-suffix partial lookup over a variable list.
fn search_partial_name<'a>(
    vars: &'a [FNiagaraConstantVariable],
    query: &str,
) -> Option<&'a FNiagaraConstantVariable> {
    if let Some(exact) = vars.iter().find(|v| v.name == query) {
        return Some(exact);
    }
    let suffix = format!(".{query}");
    vars.iter().find(|v| v.name.ends_with(&suffix))
}

/// Populate the canonical engine, system, and emitter parameter definitions.
fn build_system_parameters() -> Vec<FNiagaraConstantVariable> {
    const TABLE: &[(&str, &str, &str)] = &[
        ("Engine.WorldDeltaTime", "float", "0.0"),
        ("Engine.DeltaTime", "float", "0.0"),
        ("Engine.InvDeltaTime", "float", "0.0"),
        ("Engine.Time", "float", "0.0"),
        ("Engine.RealTime", "float", "0.0"),
        ("Engine.QualityLevel", "int32", "3"),
        ("Engine.Owner.Position", "FNiagaraPosition", "0,0,0"),
        ("Engine.Owner.Scale", "FVector3f", "1,1,1"),
        ("Engine.Owner.Velocity", "FVector3f", "0,0,0"),
        ("Engine.Owner.SystemXAxis", "FVector3f", "1,0,0"),
        ("Engine.Owner.SystemYAxis", "FVector3f", "0,1,0"),
        ("Engine.Owner.SystemZAxis", "FVector3f", "0,0,1"),
        ("Engine.Owner.LWCTile", "FVector4f", "0,0,0,0"),
        ("Engine.ExecutionCount", "int32", "0"),
        ("Engine.ExecIndex", "int32", "0"),
        ("Engine.Emitter.ID", "int32", "0"),
        ("Engine.Owner.Rotation", "FQuat4f", "0,0,0,1"),
        ("Engine.Owner.SystemLocalToWorld", "FMatrix44f", "Identity"),
        ("Engine.Owner.SystemWorldToLocal", "FMatrix44f", "Identity"),
        (
            "Engine.Owner.SystemLocalToWorldTransposed",
            "FMatrix44f",
            "Identity",
        ),
        (
            "Engine.Owner.SystemWorldToLocalTransposed",
            "FMatrix44f",
            "Identity",
        ),
        (
            "Engine.Owner.SystemLocalToWorldNoScale",
            "FMatrix44f",
            "Identity",
        ),
        (
            "Engine.Owner.SystemWorldToLocalNoScale",
            "FMatrix44f",
            "Identity",
        ),
        ("Engine.Owner.LODDistance", "float", "0.0"),
        ("Engine.Owner.LODDistanceFraction", "float", "0.0"),
        ("Engine.Owner.TimeSinceRendered", "float", "0.0"),
        ("Engine.Owner.ExecutionState", "ENiagaraExecutionState", "0"),
        ("Engine.Emitter.NumParticles", "int32", "0"),
        (
            "Engine.Emitter.SimulationPosition",
            "FNiagaraPosition",
            "0,0,0",
        ),
        ("Engine.Emitter.TotalSpawnedParticles", "int32", "0"),
        ("Engine.Emitter.SpawnCountScale", "float", "1.0"),
        ("Engine.Emitter.InstanceSeed", "int32", "0"),
        ("Engine.System.NumEmittersAlive", "int32", "0"),
        ("Engine.System.SignificanceIndex", "int32", "0"),
        ("Engine.System.RandomSeed", "int32", "0"),
        ("Engine.System.CurrentTimeStep", "int32", "0"),
        ("Engine.System.NumTimeSteps", "int32", "1"),
        ("Engine.System.TimeStepFraction", "float", "1.0"),
        ("Engine.System.NumParticles", "int32", "0"),
        ("Engine.System.NumEmitters", "int32", "0"),
        ("Engine.NumSystemInstances", "int32", "0"),
        ("Engine.GlobalSpawnCountScale", "float", "1.0"),
        ("Engine.GlobalSystemCountScale", "float", "1.0"),
        ("Engine.System.Age", "float", "0.0"),
        ("Engine.System.TickCount", "int32", "0"),
        ("Emitter.Age", "float", "0.0"),
        ("Emitter.LocalSpace", "bool", "false"),
        ("Emitter.Determinism", "bool", "false"),
        ("Emitter.OverrideGlobalSpawnCountScale", "bool", "false"),
        ("Emitter.RandomSeed", "int32", "0"),
        ("Emitter.SpawnRate", "float", "0.0"),
        ("Emitter.SpawnInterval", "float", "0.0"),
        ("Emitter.InterpSpawnStartDt", "float", "0.0"),
        ("Emitter.SpawnGroup", "int32", "0"),
    ];
    TABLE
        .iter()
        .map(|&(n, t, d)| FNiagaraConstantVariable::new(n, t, d, n))
        .collect()
}

/// Populate static switch compile-time parameters.
fn build_switch_parameters() -> Vec<FNiagaraConstantVariable> {
    const TABLE: &[(&str, &str)] = &[
        ("Emitter.LocalSpace", "bool"),
        ("Emitter.Determinism", "bool"),
        ("Emitter.OverrideGlobalSpawnCountScale", "bool"),
        ("Emitter.SimulationTarget", "ENiagaraSimTarget"),
        ("Emitter.InterpolatedSpawn", "bool"),
        ("Script.Usage", "ENiagaraScriptUsage"),
        ("Script.Context", "ENiagaraScriptContextStaticSwitch"),
        ("Function.DebugState", "ENiagaraFunctionDebugState"),
    ];
    TABLE
        .iter()
        .map(|&(n, t)| FNiagaraConstantVariable::new(n, t, "0", "Static switch parameter."))
        .collect()
}

/// Populate legacy Vec3 position variables for asset migration checks.
fn build_old_position_types() -> Vec<FNiagaraConstantVariable> {
    const NAMES: &[&str] = &[
        "Particles.Position",
        "Particles.Initial.Position",
        "Particles.Previous.Position",
        "StackContext.Position",
        "StackContext.Initial.Position",
        "StackContext.Previous.Position",
        "Engine.Owner.Position",
        "Engine.Emitter.SimulationPosition",
    ];
    NAMES
        .iter()
        .map(|&n| FNiagaraConstantVariable::new(n, "FVector3f", "0,0,0", "Legacy Vec3 position."))
        .collect()
}

/// Populate canonical `Particles.*` and `DataInstance.Alive` attributes.
fn build_particle_attributes() -> Vec<FNiagaraConstantVariable> {
    const TABLE: &[(&str, &str, &str)] = &[
        ("Particles.UniqueID", "int32", "0"),
        ("Particles.ID", "FNiagaraID", "0,0"),
        ("Particles.Position", "FNiagaraPosition", "0,0,0"),
        ("Particles.Velocity", "FVector3f", "0,0,0"),
        ("Particles.Color", "FLinearColor", "1,1,1,1"),
        ("Particles.SpriteRotation", "float", "0.0"),
        ("Particles.Age", "float", "0.0"),
        ("Particles.NormalizedAge", "float", "0.0"),
        ("Particles.SpriteSize", "FVector2f", "10,10"),
        ("Particles.SpriteFacing", "FVector3f", "1,0,0"),
        ("Particles.SpriteAlignment", "FVector3f", "0,0,1"),
        ("Particles.SubImageIndex", "float", "0.0"),
        ("Particles.DynamicMaterialParameter", "FVector4f", "0,0,0,0"),
        (
            "Particles.DynamicMaterialParameter1",
            "FVector4f",
            "0,0,0,0",
        ),
        (
            "Particles.DynamicMaterialParameter2",
            "FVector4f",
            "0,0,0,0",
        ),
        (
            "Particles.DynamicMaterialParameter3",
            "FVector4f",
            "0,0,0,0",
        ),
        ("Particles.Scale", "FVector3f", "1,1,1"),
        ("Particles.Lifetime", "float", "1.0"),
        ("Particles.MeshOrientation", "FQuat4f", "0,0,0,1"),
        ("Particles.MeshIndex", "int32", "0"),
        ("Particles.CameraOffset", "float", "0.0"),
        ("Particles.UVScale", "FVector2f", "1,1"),
        ("Particles.PivotOffset", "FVector2f", "0.5,0.5"),
        ("Particles.MaterialRandom", "float", "0.0"),
        ("Particles.LightRadius", "float", "100.0"),
        ("Particles.LightExponent", "float", "1.0"),
        ("Particles.LightEnabled", "bool", "true"),
        ("Particles.LightVolumetricScattering", "float", "0.0"),
        ("Particles.LightSpecularScale", "float", "1.0"),
        ("Particles.LightDiffuseScale", "float", "1.0"),
        ("Particles.VisibilityTag", "int32", "0"),
        ("Particles.ComponentsEnabled", "bool", "true"),
        ("Particles.RibbonID", "FNiagaraID", "0,0"),
        ("Particles.RibbonWidth", "float", "10.0"),
        ("Particles.RibbonTwist", "float", "0.0"),
        ("Particles.RibbonFacing", "FVector3f", "0,0,1"),
        ("Particles.RibbonLinkOrder", "float", "0.0"),
        ("Particles.RibbonUVDistance", "float", "0.0"),
        ("Particles.RibbonU0Override", "float", "0.0"),
        ("Particles.RibbonV0RangeOverride", "FVector2f", "0,1"),
        ("Particles.RibbonU1Override", "float", "0.0"),
        ("Particles.RibbonV1RangeOverride", "FVector2f", "0,1"),
        ("DataInstance.Alive", "bool", "true"),
    ];
    TABLE
        .iter()
        .map(|&(n, t, d)| FNiagaraConstantVariable::new(n, t, d, n))
        .collect()
}

/// Populate legacy human-readable parameter renames matching `UpdatedSystemParameters`.
fn build_legacy_renames(index_by_name: &HashMap<String, usize>) -> HashMap<String, usize> {
    const PAIRS: &[(&str, &str)] = &[
        ("System World Delta Time", "Engine.WorldDeltaTime"),
        ("System Delta Time", "Engine.DeltaTime"),
        ("System Inv Delta Time", "Engine.InvDeltaTime"),
        ("System Position", "Engine.Owner.Position"),
        ("System Velocity", "Engine.Owner.Velocity"),
        ("System X Axis", "Engine.Owner.SystemXAxis"),
        ("System Y Axis", "Engine.Owner.SystemYAxis"),
        ("System Z Axis", "Engine.Owner.SystemZAxis"),
        ("System Rotation", "Engine.Owner.Rotation"),
        ("System Local To World", "Engine.Owner.SystemLocalToWorld"),
        ("System World To Local", "Engine.Owner.SystemWorldToLocal"),
        (
            "System Local To World Transposed",
            "Engine.Owner.SystemLocalToWorldTransposed",
        ),
        (
            "System World To Local Transposed",
            "Engine.Owner.SystemWorldToLocalTransposed",
        ),
        (
            "System Local To World No Scale",
            "Engine.Owner.SystemLocalToWorldNoScale",
        ),
        (
            "System World To Local No Scale",
            "Engine.Owner.SystemWorldToLocalNoScale",
        ),
        ("Emitter Execution Count", "Engine.ExecutionCount"),
        ("Emitter Spawn Rate", "Emitter.SpawnRate"),
        ("Emitter Spawn Interval", "Emitter.SpawnInterval"),
        (
            "Emitter Interp Spawn Start Dt",
            "Emitter.InterpSpawnStartDt",
        ),
        ("Emitter Spawn Group", "Emitter.SpawnGroup"),
        ("World Delta Time", "Engine.WorldDeltaTime"),
        ("Delta Time", "Engine.DeltaTime"),
        ("Emitter Age", "Emitter.Age"),
        ("Emitter Local Space", "Emitter.LocalSpace"),
        ("Emitter Random Seed", "Emitter.RandomSeed"),
        ("Emitter Instance Seed", "Engine.Emitter.InstanceSeed"),
        ("Emitter Determinism", "Emitter.Determinism"),
        (
            "Emitter Override Global Spawn Count Scale",
            "Emitter.OverrideGlobalSpawnCountScale",
        ),
        ("Effect Position", "Engine.Owner.Position"),
        ("Effect Velocity", "Engine.Owner.Velocity"),
        ("Effect X Axis", "Engine.Owner.SystemXAxis"),
        ("Effect Y Axis", "Engine.Owner.SystemYAxis"),
        ("Effect Z Axis", "Engine.Owner.SystemZAxis"),
        ("Effect Rotation", "Engine.Owner.Rotation"),
        ("Effect Local To World", "Engine.Owner.SystemLocalToWorld"),
        ("Effect World To Local", "Engine.Owner.SystemWorldToLocal"),
        (
            "Effect Local To World Transposed",
            "Engine.Owner.SystemLocalToWorldTransposed",
        ),
        (
            "Effect World To Local Transposed",
            "Engine.Owner.SystemWorldToLocalTransposed",
        ),
        ("Execution Count", "Engine.ExecutionCount"),
        ("Spawn Rate", "Emitter.SpawnRate"),
        ("Spawn Interval", "Emitter.SpawnInterval"),
        ("Interp Spawn Start Dt", "Emitter.InterpSpawnStartDt"),
        ("Spawn Group", "Emitter.SpawnGroup"),
        ("Inv Delta Time", "Engine.InvDeltaTime"),
        ("Exec Index", "Engine.ExecIndex"),
        ("Emitter ID", "Engine.Emitter.ID"),
    ];
    let mut map = HashMap::with_capacity(PAIRS.len());
    for &(legacy, canonical) in PAIRS {
        if let Some(&idx) = index_by_name.get(canonical) {
            map.insert(legacy.to_string(), idx);
        }
    }
    map
}
