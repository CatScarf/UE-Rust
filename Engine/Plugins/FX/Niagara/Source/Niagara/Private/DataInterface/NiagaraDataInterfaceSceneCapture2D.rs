/// Source selection policy matching UE `ENDISceneCapture2DSourceMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDISceneCapture2DSourceMode {
    #[default]
    UserParameterThenAttachParent,
    UserParameterOnly,
    AttachParentOnly,
    Managed,
}

/// Auto-move offset application mode matching UE `ENDISceneCapture2DOffsetMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDISceneCapture2DOffsetMode {
    #[default]
    Disabled,
    RelativeLocal,
    RelativeWorld,
    AbsoluteWorld,
}

/// Camera projection mode for managed 2D scene captures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ESceneCaptureProjectionType {
    #[default]
    Perspective,
    Orthographic,
}

/// Per-instance runtime state for `UNiagaraDataInterfaceSceneCapture2D`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNDISceneCapture2DInstanceData {
    pub capture_location: [f64; 3],
    pub capture_rotation_deg: [f32; 3],
    pub previous_capture_location: [f64; 3],
    pub texture_size: [i32; 2],
    pub fov_degrees: f32,
    pub ortho_width: f32,
    pub projection_type: ESceneCaptureProjectionType,
    pub change_id: u32,
    pub captures_triggered: u64,
    pub b_valid: bool,
}

impl Default for FNDISceneCapture2DInstanceData {
    /// Construct default capture state at the origin looking down +X.
    fn default() -> Self {
        Self {
            capture_location: [0.0; 3],
            capture_rotation_deg: [0.0; 3],
            previous_capture_location: [0.0; 3],
            texture_size: [128, 128],
            fov_degrees: 90.0,
            ortho_width: 512.0,
            projection_type: ESceneCaptureProjectionType::Perspective,
            change_id: 0,
            captures_triggered: 0,
            b_valid: false,
        }
    }
}

impl FNDISceneCapture2DInstanceData {
    /// Project a world position onto `[0, 1]^2` UV coordinates (assuming camera looks down +X, +Y right, +Z up).
    pub fn project_world_to_uv(&self, world_pos: [f64; 3]) -> Option<[f32; 2]> {
        let rel_x = (world_pos[0] - self.capture_location[0]) as f32;
        let rel_y = (world_pos[1] - self.capture_location[1]) as f32;
        let rel_z = (world_pos[2] - self.capture_location[2]) as f32;
        if rel_x <= 1e-4 {
            return None;
        }
        let aspect = (self.texture_size[0].max(1) as f32) / (self.texture_size[1].max(1) as f32);
        let (ndc_x, ndc_y) = match self.projection_type {
            ESceneCaptureProjectionType::Perspective => {
                let half_tan_x = (self.fov_degrees.clamp(1.0, 179.0).to_radians() * 0.5).tan();
                let half_tan_y = half_tan_x / aspect;
                (rel_y / (rel_x * half_tan_x), rel_z / (rel_x * half_tan_y))
            }
            ESceneCaptureProjectionType::Orthographic => {
                let half_w = (self.ortho_width * 0.5).max(1e-4);
                let half_h = half_w / aspect;
                (rel_y / half_w, rel_z / half_h)
            }
        };
        Some([0.5 * ndc_x + 0.5, 0.5 - 0.5 * ndc_y])
    }
}

/// Niagara Data Interface controlling and sampling a 2D Scene Capture (`UNiagaraDataInterfaceSceneCapture2D`).
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceSceneCapture2D {
    pub source_mode: ENDISceneCapture2DSourceMode,
    pub scene_capture_user_parameter: String,
    pub b_auto_move_with_component: bool,
    pub auto_move_offset_location_mode: ENDISceneCapture2DOffsetMode,
    pub auto_move_offset_location: [f64; 3],
    pub auto_move_offset_rotation_mode: ENDISceneCapture2DOffsetMode,
    pub auto_move_offset_rotation_deg: [f32; 3],
    pub managed_texture_size: [i32; 2],
    pub managed_projection_type: ESceneCaptureProjectionType,
    pub managed_fov_angle: f32,
    pub managed_ortho_width: f32,
    pub managed_lod_distance_factor: f32,
    pub b_managed_capture_every_frame: bool,
    pub b_managed_capture_on_movement: bool,
    pub b_managed_hide_attach_component: bool,
    pub managed_hidden_actors: Vec<u64>,
    pub managed_show_only_actors: Vec<u64>,
    pub change_id: u32,
}

impl Default for UNiagaraDataInterfaceSceneCapture2D {
    /// Construct a SceneCapture2D DI matching UE 6 property defaults.
    fn default() -> Self {
        Self {
            source_mode: ENDISceneCapture2DSourceMode::UserParameterThenAttachParent,
            scene_capture_user_parameter: String::new(),
            b_auto_move_with_component: false,
            auto_move_offset_location_mode: ENDISceneCapture2DOffsetMode::Disabled,
            auto_move_offset_location: [0.0; 3],
            auto_move_offset_rotation_mode: ENDISceneCapture2DOffsetMode::Disabled,
            auto_move_offset_rotation_deg: [0.0; 3],
            managed_texture_size: [128, 128],
            managed_projection_type: ESceneCaptureProjectionType::Perspective,
            managed_fov_angle: 90.0,
            managed_ortho_width: 512.0,
            managed_lod_distance_factor: 1.0,
            b_managed_capture_every_frame: true,
            b_managed_capture_on_movement: false,
            b_managed_hide_attach_component: true,
            managed_hidden_actors: Vec::new(),
            managed_show_only_actors: Vec::new(),
            change_id: 0,
        }
    }
}

impl UNiagaraDataInterfaceSceneCapture2D {
    /// Initialize per-instance capture state from managed defaults.
    pub fn init_per_instance_data(&self) -> FNDISceneCapture2DInstanceData {
        FNDISceneCapture2DInstanceData {
            texture_size: self.managed_texture_size,
            fov_degrees: self.managed_fov_angle,
            ortho_width: self.managed_ortho_width,
            projection_type: self.managed_projection_type,
            change_id: self.change_id,
            b_valid: true,
            ..Default::default()
        }
    }

    /// Replace managed show-only actors and bump `change_id`.
    pub fn set_managed_show_only_actors(&mut self, actors: Vec<u64>) {
        self.managed_show_only_actors = actors;
        self.change_id = self.change_id.wrapping_add(1);
    }

    /// Replace managed hidden actors and bump `change_id`.
    pub fn set_managed_hidden_actors(&mut self, actors: Vec<u64>) {
        self.managed_hidden_actors = actors;
        self.change_id = self.change_id.wrapping_add(1);
    }

    /// Advance per-frame capture transform (with auto-move offsets) and trigger capture if required.
    pub fn per_instance_tick(
        &self,
        inst: &mut FNDISceneCapture2DInstanceData,
        owner_location: [f64; 3],
        owner_rotation_deg: [f32; 3],
    ) -> bool {
        inst.previous_capture_location = inst.capture_location;
        if self.b_auto_move_with_component {
            inst.capture_location = match self.auto_move_offset_location_mode {
                ENDISceneCapture2DOffsetMode::Disabled => owner_location,
                ENDISceneCapture2DOffsetMode::RelativeLocal
                | ENDISceneCapture2DOffsetMode::RelativeWorld => [
                    owner_location[0] + self.auto_move_offset_location[0],
                    owner_location[1] + self.auto_move_offset_location[1],
                    owner_location[2] + self.auto_move_offset_location[2],
                ],
                ENDISceneCapture2DOffsetMode::AbsoluteWorld => self.auto_move_offset_location,
            };
            inst.capture_rotation_deg = match self.auto_move_offset_rotation_mode {
                ENDISceneCapture2DOffsetMode::Disabled => owner_rotation_deg,
                ENDISceneCapture2DOffsetMode::RelativeLocal
                | ENDISceneCapture2DOffsetMode::RelativeWorld => [
                    owner_rotation_deg[0] + self.auto_move_offset_rotation_deg[0],
                    owner_rotation_deg[1] + self.auto_move_offset_rotation_deg[1],
                    owner_rotation_deg[2] + self.auto_move_offset_rotation_deg[2],
                ],
                ENDISceneCapture2DOffsetMode::AbsoluteWorld => self.auto_move_offset_rotation_deg,
            };
        }
        let moved = (0..3)
            .any(|i| (inst.capture_location[i] - inst.previous_capture_location[i]).abs() > 1e-6);
        let changed = inst.change_id != self.change_id;
        inst.change_id = self.change_id;
        let should_capture = self.b_managed_capture_every_frame
            || (self.b_managed_capture_on_movement && moved)
            || changed;
        if should_capture {
            inst.captures_triggered += 1;
        }
        should_capture
    }
}
