use crate::niagara_baker_output::UNiagaraBakerOutput;

/// Sparse volume texture baker output matching UE `UNiagaraBakerOutputSparseVolumeTexture`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraBakerOutputSparseVolumeTexture {
    pub base: UNiagaraBakerOutput,
    pub source_binding_name: String,
    pub volume_world_space_size_binding: String,
    pub sparse_volume_texture_asset_path_format: String,
    pub enable_looped_output: bool,
    pub looped_sparse_volume_texture_asset_path_format: String,
    pub start_time: f32,
    pub blend_duration: f32,
    pub name_number: i32,
}

impl UNiagaraBakerOutputSparseVolumeTexture {
    /// Compare baker outputs for equality matching `UNiagaraBakerOutputSparseVolumeTexture::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.base.output_name == other.base.output_name
            && self.source_binding_name == other.source_binding_name
            && self.volume_world_space_size_binding == other.volume_world_space_size_binding
            && self.sparse_volume_texture_asset_path_format
                == other.sparse_volume_texture_asset_path_format
            && self.enable_looped_output == other.enable_looped_output
            && self.looped_sparse_volume_texture_asset_path_format
                == other.looped_sparse_volume_texture_asset_path_format
            && self.start_time == other.start_time
            && self.blend_duration == other.blend_duration
    }

    /// Generate default output name `"SparseVolume_<num>"` (`MakeOutputName`).
    pub fn make_output_name(&self) -> String {
        format!("SparseVolume_{}", self.name_number)
    }
}
