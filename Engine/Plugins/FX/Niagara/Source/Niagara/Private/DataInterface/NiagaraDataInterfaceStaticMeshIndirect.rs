use crate::niagara_data_interface::{FNiagaraDIFunctionSig, FNiagaraDISetShaderParametersContext};
use crate::niagara_data_interface_utilities::{
    FNiagaraDIParameterStoreView, FNiagaraUtilityScriptView, for_each_gpu_function,
};

/// Template shader file matching `NDIStaticMeshIndirectLocal::TemplateShaderFile`.
pub const STATIC_MESH_INDIRECT_TEMPLATE_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceStaticMeshIndirectTemplate.ush";
/// Distance field signed-distance query function name matching `QueryDistanceFieldName`.
pub const QUERY_DISTANCE_FIELD_NAME: &str = "QueryDistanceField";
/// Distance field closest-point query function name matching `GetClosestPointOnMeshDistanceFieldName`.
pub const GET_CLOSEST_POINT_ON_MESH_DISTANCE_FIELD_NAME: &str =
    "GetClosestPointOnMeshDistanceField";

/// Included distance-field object buffer struct name.
pub const DF_OBJECT_BUFFER_STRUCT: &str = "FDistanceFieldObjectBufferParameters";
/// Included distance-field atlas struct name.
pub const DF_ATLAS_STRUCT: &str = "FDistanceFieldAtlasParameters";
/// Included static mesh data manager struct name.
pub const STATIC_MESH_MANAGER_STRUCT: &str = "FNiagaraDataManager_StaticMesh_Parameters";

/// Compiled usage flags matching `FNDIStaticMeshIndirectCompiledData`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDIStaticMeshIndirectCompiledData {
    pub used_by_cpu: bool,
    pub used_by_gpu: bool,
    pub needs_cpu_access: bool,
    pub requires_distance_fields: bool,
}

impl FNDIStaticMeshIndirectCompiledData {
    /// Inspect GPU function calls across a system via `FNiagaraDataInterfaceUtilities::ForEachGpuFunction`.
    pub fn init(
        &mut self,
        owner_di_id: u64,
        scripts: &[FNiagaraUtilityScriptView],
        exposed_store: &FNiagaraDIParameterStoreView,
    ) {
        self.used_by_cpu = false;
        self.used_by_gpu = false;
        self.needs_cpu_access = false;
        self.requires_distance_fields = false;

        for_each_gpu_function(owner_di_id, scripts, exposed_store, |_script, gen_fn| {
            self.used_by_gpu = true;
            if gen_fn.definition_name == QUERY_DISTANCE_FIELD_NAME
                || gen_fn.definition_name == GET_CLOSEST_POINT_ON_MESH_DISTANCE_FIELD_NAME
            {
                self.requires_distance_fields = true;
            }
            true
        });
    }
}

/// Shader binding decision returned by `SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FStaticMeshIndirectShaderBindResult {
    pub distance_field_data_bound: bool,
    pub static_mesh_manager_bound: bool,
}

/// Indirect static-mesh distance-field data interface matching `UNiagaraDataInterfaceStaticMeshIndirect`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceStaticMeshIndirect {
    pub compiled_data: FNDIStaticMeshIndirectCompiledData,
}

impl UNiagaraDataInterfaceStaticMeshIndirect {
    /// Return compiled data populated by `PostCompile`.
    pub fn get_compiled_data(&self) -> FNDIStaticMeshIndirectCompiledData {
        self.compiled_data
    }

    /// Return true when distance field queries are used matching `RequiresEarlyViewData`.
    pub fn requires_early_view_data(&self) -> bool {
        self.compiled_data.requires_distance_fields
    }

    /// Populate compiled flags from GPU scripts matching `PostCompile`.
    pub fn post_compile(
        &mut self,
        owner_di_id: u64,
        scripts: &[FNiagaraUtilityScriptView],
        exposed_store: &FNiagaraDIParameterStoreView,
    ) {
        self.compiled_data.init(owner_di_id, scripts, exposed_store);
    }

    /// Append required common distance-field HLSL includes matching `GetCommonHLSL`.
    pub fn get_common_hlsl(out_hlsl: &mut String) {
        out_hlsl.push_str("#include \"/Engine/Private/DistanceFieldLightingShared.ush\"\n");
        out_hlsl.push_str("#include \"/Engine/Private/MeshDistanceFieldCommon.ush\"\n");
    }

    /// Return true for supported GPU distance field functions matching `GetFunctionHLSL`.
    pub fn get_function_hlsl(definition_name: &str) -> bool {
        definition_name == GET_CLOSEST_POINT_ON_MESH_DISTANCE_FIELD_NAME
            || definition_name == QUERY_DISTANCE_FIELD_NAME
    }

    /// Return exposed GPU distance field signatures matching `GetFunctionsInternal`.
    pub fn get_functions_internal() -> Vec<FNiagaraDIFunctionSig> {
        vec![
            FNiagaraDIFunctionSig {
                name: QUERY_DISTANCE_FIELD_NAME.to_string(),
                input_types: vec![
                    "StaticMeshIndirect".into(),
                    "Bool".into(),
                    "Position".into(),
                    "StaticMeshID".into(),
                    "Bool".into(),
                    "Float".into(),
                ],
                output_types: vec!["Bool".into(), "Float".into()],
            },
            FNiagaraDIFunctionSig {
                name: GET_CLOSEST_POINT_ON_MESH_DISTANCE_FIELD_NAME.to_string(),
                input_types: vec![
                    "StaticMeshIndirect".into(),
                    "Bool".into(),
                    "Position".into(),
                    "StaticMeshID".into(),
                    "Bool".into(),
                    "Float".into(),
                ],
                output_types: vec![
                    "Bool".into(),
                    "Float".into(),
                    "Position".into(),
                    "Vec3".into(),
                    "Float".into(),
                    "Bool".into(),
                ],
            },
        ]
    }

    /// Return the included parameter struct names matching `BuildShaderParameters`.
    pub fn build_shader_parameter_structs() -> [&'static str; 3] {
        [
            DF_OBJECT_BUFFER_STRUCT,
            DF_ATLAS_STRUCT,
            STATIC_MESH_MANAGER_STRUCT,
        ]
    }

    /// Determine whether distance-field structs are bound matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        ctx: &FNiagaraDISetShaderParametersContext,
        object_buffer_size: u16,
        atlas_size: u16,
    ) -> FStaticMeshIndirectShaderBindResult {
        let obj_bound = ctx
            .get_parameter_included_struct(DF_OBJECT_BUFFER_STRUCT)
            .is_some_and(|off| ctx.is_struct_bound(off, object_buffer_size));
        let atlas_bound = ctx
            .get_parameter_included_struct(DF_ATLAS_STRUCT)
            .is_some_and(|off| ctx.is_struct_bound(off, atlas_size));
        FStaticMeshIndirectShaderBindResult {
            distance_field_data_bound: obj_bound || atlas_bound,
            static_mesh_manager_bound: true,
        }
    }
}
