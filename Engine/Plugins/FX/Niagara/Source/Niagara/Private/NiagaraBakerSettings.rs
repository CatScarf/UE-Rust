use ue_core::transform::FQuat;

const KINDA_SMALL_NUMBER: f32 = 1.0e-4;

/// Camera view modes matching UE `ENiagaraBakerViewMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(usize)]
pub enum ENiagaraBakerViewMode {
    #[default]
    Perspective = 0,
    OrthoFront = 1,
    OrthoBack = 2,
    OrthoLeft = 3,
    OrthoRight = 4,
    OrthoTop = 5,
    OrthoBottom = 6,
}

impl ENiagaraBakerViewMode {
    /// Total number of standard view modes (`ENiagaraBakerViewMode::Num`).
    pub const NUM: usize = 7;

    /// Convert an index `0..7` into a view mode.
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::OrthoFront,
            2 => Self::OrthoBack,
            3 => Self::OrthoLeft,
            4 => Self::OrthoRight,
            5 => Self::OrthoTop,
            6 => Self::OrthoBottom,
            _ => Self::Perspective,
        }
    }
}

/// Per-camera baker configuration matching `FNiagaraBakerCameraSettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraBakerCameraSettings {
    pub view_mode: ENiagaraBakerViewMode,
    pub viewport_location: [f64; 3],
    pub viewport_rotation: [f64; 3],
    pub orbit_distance: f32,
    pub fov: f32,
    pub ortho_width: f32,
    pub use_aspect_ratio: bool,
    pub aspect_ratio: f32,
}

impl Default for FNiagaraBakerCameraSettings {
    /// Construct default perspective camera settings.
    fn default() -> Self {
        Self {
            view_mode: ENiagaraBakerViewMode::Perspective,
            viewport_location: [0.0, 0.0, 0.0],
            viewport_rotation: [0.0, 0.0, 0.0],
            orbit_distance: 200.0,
            fov: 60.0,
            ortho_width: 512.0,
            use_aspect_ratio: false,
            aspect_ratio: 1.0,
        }
    }
}

impl FNiagaraBakerCameraSettings {
    /// Return true when configured in perspective mode (`IsPerspective`).
    pub fn is_perspective(&self) -> bool {
        self.view_mode == ENiagaraBakerViewMode::Perspective
    }

    /// Reset camera fields to UE defaults for `self.view_mode` (`ResetToDefault`).
    pub fn reset_to_default(&mut self) {
        self.viewport_location = [0.0, 0.0, 0.0];
        self.viewport_rotation = [0.0, 0.0, 0.0];
        self.orbit_distance = 200.0;
        self.fov = 60.0;
        self.ortho_width = 512.0;
        self.use_aspect_ratio = false;
        self.aspect_ratio = 1.0;
    }
}

/// Output texture specification matching `UNiagaraBakerOutputTexture2D`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraBakerOutputTexture2D {
    pub output_name: String,
    pub source_binding: String,
    pub frame_size: [i32; 2],
    pub atlas_texture_size: [i32; 2],
    pub atlas_asset_path_format: String,
}

impl Default for FNiagaraBakerOutputTexture2D {
    /// Construct the default texture output entry.
    fn default() -> Self {
        Self {
            output_name: "DefaultOutput".to_string(),
            source_binding: "SceneColor".to_string(),
            frame_size: [128, 128],
            atlas_texture_size: [1024, 1024],
            atlas_asset_path_format: String::new(),
        }
    }
}

/// Frame interpolation indices returned by `GetOutputFrameIndices`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraBakerOutputFrameIndices {
    pub num_frames: i32,
    pub normalized_time: f32,
    pub frame_index_a: i32,
    pub frame_index_b: i32,
    pub interp: f32,
}

/// Legacy deprecated texture output record migrated in `UNiagaraBakerSettings::PostLoad`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraBakerTextureSettingsDeprecated {
    pub output_name: String,
    pub source_binding: String,
    pub use_frame_size: bool,
    pub frame_size: [i32; 2],
    pub texture_size: [i32; 2],
    pub generated_package_path: Option<String>,
}

/// Niagara baker settings matching UE `UNiagaraBakerSettings`.
#[derive(Clone, Debug)]
pub struct UNiagaraBakerSettings {
    pub start_seconds: f32,
    pub duration_seconds: f32,
    pub frames_per_second: i32,
    pub num_frames: i32,
    pub lock_to_simulation_frame_rate: bool,
    pub preview_looping: bool,
    pub render_component_only: bool,
    pub preview_looped_output: bool,
    pub override_frames_per_dimension: bool,
    pub frames_per_dimension: [i32; 2],
    pub camera_settings: Vec<FNiagaraBakerCameraSettings>,
    pub current_camera_index: usize,
    pub outputs: Vec<FNiagaraBakerOutputTexture2D>,
}

impl Default for UNiagaraBakerSettings {
    /// Initialize default baker settings with 7 cameras and 1 default texture output.
    fn default() -> Self {
        let mut cameras = Vec::with_capacity(ENiagaraBakerViewMode::NUM);
        for i in 0..ENiagaraBakerViewMode::NUM {
            let mut cam = FNiagaraBakerCameraSettings {
                view_mode: ENiagaraBakerViewMode::from_index(i),
                ..Default::default()
            };
            cam.reset_to_default();
            cameras.push(cam);
        }
        Self {
            start_seconds: 0.0,
            duration_seconds: 4.0,
            frames_per_second: 60,
            num_frames: 64,
            lock_to_simulation_frame_rate: false,
            preview_looping: true,
            render_component_only: true,
            preview_looped_output: true,
            override_frames_per_dimension: false,
            frames_per_dimension: [8, 8],
            camera_settings: cameras,
            current_camera_index: 0,
            outputs: vec![FNiagaraBakerOutputTexture2D::default()],
        }
    }
}

impl UNiagaraBakerSettings {
    /// Return the currently selected camera settings.
    pub fn get_current_camera(&self) -> &FNiagaraBakerCameraSettings {
        self.camera_settings
            .get(self.current_camera_index)
            .unwrap_or(&self.camera_settings[0])
    }

    /// Compare two baker settings objects matching `UNiagaraBakerSettings::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.camera_settings == other.camera_settings
            && self.current_camera_index == other.current_camera_index
            && self.outputs == other.outputs
            && (self.start_seconds - other.start_seconds).abs() <= KINDA_SMALL_NUMBER
            && (self.duration_seconds - other.duration_seconds).abs() <= KINDA_SMALL_NUMBER
            && self.num_frames == other.num_frames
            && self.frames_per_second == other.frames_per_second
            && self.override_frames_per_dimension == other.override_frames_per_dimension
            && self.get_frames_per_dimension() == other.get_frames_per_dimension()
            && self.preview_looping == other.preview_looping
            && self.render_component_only == other.render_component_only
            && self.preview_looped_output == other.preview_looped_output
    }

    /// Compute effective camera world location including perspective orbit offset (`GetCameraLocation`).
    pub fn get_camera_location(&self) -> [f64; 3] {
        let cam = self.get_current_camera();
        if cam.is_perspective() {
            let rot = FQuat::from_rotator(cam.viewport_rotation);
            let orbit = rot.rotate([0.0, 0.0, f64::from(cam.orbit_distance)]);
            [
                cam.viewport_location[0] - orbit[0],
                cam.viewport_location[1] - orbit[1],
                cam.viewport_location[2] - orbit[2],
            ]
        } else {
            cam.viewport_location
        }
    }

    /// Return the 4x4 basis viewport matrix for the current view mode (`GetViewportMatrix`).
    pub fn get_viewport_matrix(&self) -> [[f64; 4]; 4] {
        match self.get_current_camera().view_mode {
            ENiagaraBakerViewMode::OrthoFront => [
                [0.0, 0.0, -1.0, 0.0],
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            ENiagaraBakerViewMode::OrthoBack => [
                [0.0, 0.0, 1.0, 0.0],
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            ENiagaraBakerViewMode::OrthoLeft => [
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            ENiagaraBakerViewMode::OrthoRight => [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, -1.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            ENiagaraBakerViewMode::OrthoTop => [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0, 0.0],
                [0.0, 0.0, -1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            ENiagaraBakerViewMode::OrthoBottom => [
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            ENiagaraBakerViewMode::Perspective => [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Set start time clamped to `>= 0` (`SetStartSeconds`).
    pub fn set_start_seconds(&mut self, start_seconds: f32) {
        self.start_seconds = start_seconds.max(0.0);
    }

    /// Set duration from `end_seconds - start_seconds` clamped to `KINDA_SMALL_NUMBER` (`SetEndSeconds`).
    pub fn set_end_seconds(&mut self, end_seconds: f32) {
        self.duration_seconds = (end_seconds - self.start_seconds).max(KINDA_SMALL_NUMBER);
    }

    /// Return derived frame rate `NumFrames / DurationSeconds` (`GetFrameRate`).
    pub fn get_frame_rate(&self) -> f32 {
        if self.duration_seconds > 0.0 {
            (self.num_frames as f32) / self.duration_seconds
        } else {
            0.0
        }
    }

    /// Set frame count from desired frame rate matching `SetFrameRate`.
    pub fn set_frame_rate(&mut self, frame_rate: f32) {
        self.num_frames = (frame_rate.max(0.0) * self.duration_seconds)
            .round()
            .max(1.0) as i32;
    }

    /// Update `num_frames` while preserving existing frame rate (`SetNumFrames`).
    pub fn set_num_frames(&mut self, num_frames: i32) {
        let rate = self.get_frame_rate();
        self.num_frames = num_frames.max(1);
        if rate > 0.0 {
            self.duration_seconds = (self.num_frames as f32) / rate;
        }
    }

    /// Compute atlas grid `(X, Y)` dimensions matching `GetFramesPerDimension`.
    pub fn get_frames_per_dimension(&self) -> [i32; 2] {
        let clamped = self.num_frames.max(1);
        let frames_x = if self.override_frames_per_dimension {
            self.frames_per_dimension[0].max(1)
        } else {
            (clamped as f32).sqrt().ceil() as i32
        };
        let frames_y = (clamped + frames_x - 1) / frames_x;
        [frames_x, frames_y]
    }

    /// Compute frame interpolation indices at `relative_time` matching `GetOutputFrameIndices`.
    pub fn get_output_frame_indices(
        &self,
        output_index: usize,
        relative_time: f32,
    ) -> FNiagaraBakerOutputFrameIndices {
        if output_index >= self.outputs.len() {
            return FNiagaraBakerOutputFrameIndices::default();
        }
        let num_frames = self.num_frames.max(1);
        let raw_norm = if self.duration_seconds > 0.0 {
            (relative_time / self.duration_seconds).max(0.0)
        } else {
            0.0
        };
        let normalized_time = if self.preview_looping {
            raw_norm - raw_norm.floor()
        } else {
            raw_norm.min(0.9999)
        };
        let frame_time = normalized_time * (num_frames as f32);
        let frame_index_a = frame_time.floor() as i32;
        let frame_index_b = if self.preview_looping {
            (frame_index_a + 1) % num_frames
        } else {
            (frame_index_a + 1).min(num_frames - 1)
        };
        FNiagaraBakerOutputFrameIndices {
            num_frames,
            normalized_time,
            frame_index_a,
            frame_index_b,
            interp: frame_time - (frame_index_a as f32),
        }
    }

    /// Migrate legacy outputs and pre-`BakerExplicitNumFrames` counts matching `PostLoad`.
    pub fn post_load_migrate(
        &mut self,
        legacy_outputs: &[FNiagaraBakerTextureSettingsDeprecated],
        pre_explicit_num_frames: bool,
    ) {
        if !legacy_outputs.is_empty() {
            self.outputs.clear();
            let fx = self.frames_per_dimension[0].max(1);
            let fy = self.frames_per_dimension[1].max(1);
            for tex in legacy_outputs {
                let (frame_size, atlas_size) = if tex.use_frame_size {
                    (
                        tex.frame_size,
                        [tex.frame_size[0] * fx, tex.frame_size[1] * fy],
                    )
                } else {
                    (
                        [tex.texture_size[0] / fx, tex.texture_size[1] / fy],
                        tex.texture_size,
                    )
                };
                self.outputs.push(FNiagaraBakerOutputTexture2D {
                    output_name: if tex.output_name.is_empty() {
                        "DefaultOutput".to_string()
                    } else {
                        tex.output_name.clone()
                    },
                    source_binding: tex.source_binding.clone(),
                    frame_size,
                    atlas_texture_size: atlas_size,
                    atlas_asset_path_format: tex.generated_package_path.clone().unwrap_or_default(),
                });
            }
        }
        if pre_explicit_num_frames {
            self.num_frames = (self.frames_per_dimension[0] * self.frames_per_dimension[1]).max(1);
            self.override_frames_per_dimension = true;
        }
    }
}
