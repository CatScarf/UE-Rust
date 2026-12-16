use crate::niagara_baker_output::UNiagaraBakerOutput;

/// Volume texture baker output matching UE `UNiagaraBakerOutputVolumeTexture`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraBakerOutputVolumeTexture {
    pub base: UNiagaraBakerOutput,
    pub source_binding_name: String,
    pub generate_assets: bool,
    pub asset_path_format: String,
    pub export_generated: bool,
    pub export_path_format: String,
    pub name_number: i32,
}

impl UNiagaraBakerOutputVolumeTexture {
    /// Compare generation-impacting fields (`base` + `source_binding_name`), ignoring export paths (`Equals`).
    pub fn equals(&self, other: &Self) -> bool {
        self.base.output_name == other.base.output_name
            && self.source_binding_name == other.source_binding_name
    }

    /// Generate default output name `"Volume_<num>"` (`MakeOutputName`).
    pub fn make_output_name(&self) -> String {
        format!("Volume_{}", self.name_number)
    }
}
