use crate::niagara_baker_output::UNiagaraBakerOutput;
use crate::niagara_baker_settings::UNiagaraBakerSettings;

/// 2D flipbook / frame baker output matching UE `UNiagaraBakerOutputTexture2D`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraBakerOutputTexture2D {
    pub base: UNiagaraBakerOutput,
    pub source_binding_name: String,
    pub generate_atlas: bool,
    pub generate_frames: bool,
    pub export_frames: bool,
    pub frame_size: [i32; 2],
    pub atlas_texture_size: [i32; 2],
}

impl Default for UNiagaraBakerOutputTexture2D {
    /// Construct UE defaults for `UNiagaraBakerOutputTexture2D`.
    fn default() -> Self {
        Self {
            base: UNiagaraBakerOutput::new("Texture2D_0"),
            source_binding_name: "SceneColor".to_string(),
            generate_atlas: true,
            generate_frames: false,
            export_frames: false,
            frame_size: [128, 128],
            atlas_texture_size: [1024, 1024],
        }
    }
}

impl UNiagaraBakerOutputTexture2D {
    /// Format numbered default output name matching `MakeOutputName`.
    pub fn make_output_name(number: i32) -> String {
        format!("Texture2D_{number}")
    }

    /// Recompute `atlas_texture_size = max(frame_size, 1) * frames_per_dimension` (`ApplyAtlasLayout`).
    pub fn apply_atlas_layout(&mut self, baker_settings: &UNiagaraBakerSettings) {
        self.frame_size[0] = self.frame_size[0].max(1);
        self.frame_size[1] = self.frame_size[1].max(1);
        let fpd = baker_settings.get_frames_per_dimension();
        self.atlas_texture_size = [self.frame_size[0] * fpd[0], self.frame_size[1] * fpd[1]];
    }

    /// Derive `frame_size` from an edited `atlas_texture_size` and snap layout (`PostEditChangeProperty`).
    pub fn on_atlas_texture_size_edited(&mut self, baker_settings: &UNiagaraBakerSettings) {
        let fpd = baker_settings.get_frames_per_dimension();
        let dx = fpd[0].max(1);
        let dy = fpd[1].max(1);
        self.frame_size[0] = self.atlas_texture_size[0].max(1) / dx;
        self.frame_size[1] = self.atlas_texture_size[1].max(1) / dy;
        self.apply_atlas_layout(baker_settings);
    }

    /// Detect mismatch between expected and configured atlas dimensions (`FindWarnings`).
    pub fn find_warnings(&self, baker_settings: &UNiagaraBakerSettings) -> Vec<String> {
        let mut warnings = Vec::new();
        if self.generate_atlas {
            let fpd = baker_settings.get_frames_per_dimension();
            let expected = [self.frame_size[0] * fpd[0], self.frame_size[1] * fpd[1]];
            if self.atlas_texture_size != expected {
                warnings.push(format!(
                    "Output '{}' expected atlas size ({} x {}) does not match atlas size ({} x {})",
                    self.base.output_name,
                    expected[0],
                    expected[1],
                    self.atlas_texture_size[0],
                    self.atlas_texture_size[1]
                ));
            }
        }
        warnings
    }
}
