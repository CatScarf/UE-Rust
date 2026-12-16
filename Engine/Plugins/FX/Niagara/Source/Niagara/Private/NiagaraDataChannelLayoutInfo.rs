use std::collections::BTreeMap;

use crate::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};

/// Input variable descriptor for building a Niagara Data Channel layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNdcLayoutInputVariable {
    pub name: String,
    pub type_name: String,
    pub is_enum: bool,
    pub layout_info: FNiagaraTypeLayoutInfo,
}

/// Game-thread LWC variable index map matching `FNiagaraDataChannelGameDataLayout`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataChannelGameDataLayout {
    pub variable_indices: BTreeMap<(String, String), usize>,
    pub lwc_converter_types: Vec<String>,
    pub unresolved_type_warnings: u32,
}

impl FNiagaraDataChannelGameDataLayout {
    /// Populate LWC variable index lookup and converter descriptors (`Init`).
    pub fn init(&mut self, variables: &[FNdcLayoutInputVariable]) {
        self.variable_indices.clear();
        self.lwc_converter_types.clear();
        self.unresolved_type_warnings = 0;

        for var in variables {
            if var.type_name.is_empty() {
                self.unresolved_type_warnings += 1;
            }
            let lwc_type = map_to_lwc_type(&var.type_name);
            let idx = self.variable_indices.len();
            self.variable_indices
                .insert((var.name.clone(), lwc_type.clone()), idx);
            self.lwc_converter_types.push(lwc_type);
        }
    }
}

/// Shared CPU/GPU compiled layout descriptor matching UE `FNiagaraDataChannelLayoutInfo`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataChannelLayoutInfo {
    pub game_data_layout: FNiagaraDataChannelGameDataLayout,
    pub keep_previous_frame_data: bool,
    pub compiled_data_cpu: FNiagaraDataSetCompiledData,
    pub compiled_data_gpu: FNiagaraDataSetCompiledData,
}

impl FNiagaraDataChannelLayoutInfo {
    /// Build game-data, CPU simulation, and GPU simulation layouts (`FNiagaraDataChannelLayoutInfo`).
    pub fn build(variables: &[FNdcLayoutInputVariable], keep_previous_frame_data: bool) -> Self {
        let mut game_data_layout = FNiagaraDataChannelGameDataLayout::default();
        game_data_layout.init(variables);

        let mut compiled_data_cpu = FNiagaraDataSetCompiledData::default();
        let mut compiled_data_gpu = FNiagaraDataSetCompiledData::default();

        for ndc_var in variables {
            let sim_type = if ndc_var.is_enum {
                ndc_var.type_name.clone()
            } else {
                map_to_simulation_friendly_type(&ndc_var.type_name)
            };
            let var = FNiagaraVariableBase {
                name: ndc_var.name.clone(),
                type_name: sim_type,
                layout_info: ndc_var.layout_info,
            };
            compiled_data_cpu.variables.push(var.clone());
            compiled_data_gpu.variables.push(var);
        }
        compiled_data_cpu.build_layout();
        compiled_data_gpu.build_layout();

        Self {
            game_data_layout,
            keep_previous_frame_data,
            compiled_data_cpu,
            compiled_data_gpu,
        }
    }

    /// Release compiled CPU/GPU dataset layouts matching `~FNiagaraDataChannelLayoutInfo`.
    pub fn empty(&mut self) {
        self.compiled_data_cpu = FNiagaraDataSetCompiledData::default();
        self.compiled_data_gpu = FNiagaraDataSetCompiledData::default();
    }
}

/// Convert Niagara simulation type name to its LWC game-data counterpart (`GetLWCType`).
fn map_to_lwc_type(type_name: &str) -> String {
    match type_name {
        "NiagaraPosition" => "FVector".to_string(),
        "Vec3" | "Vector3f" => "FVector3d".to_string(),
        "Vec2" | "Vector2f" => "FVector2D".to_string(),
        "Vec4" | "Vector4f" => "FVector4d".to_string(),
        "Quat" | "Quat4f" => "FQuat4d".to_string(),
        other => other.to_string(),
    }
}

/// Convert game-facing LWC type to simulation-friendly struct (`FindNiagaraFriendlyTopLevelStruct`).
fn map_to_simulation_friendly_type(type_name: &str) -> String {
    match type_name {
        "FVector" => "NiagaraPosition".to_string(),
        "FVector3d" => "Vec3".to_string(),
        "FVector2D" => "Vec2".to_string(),
        "FVector4d" => "Vec4".to_string(),
        "FQuat4d" => "Quat".to_string(),
        other => other.to_string(),
    }
}
