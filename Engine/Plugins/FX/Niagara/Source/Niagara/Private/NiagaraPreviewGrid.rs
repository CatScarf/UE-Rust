use hashbrown::HashMap;

/// Reset behavior for preview cells matching `ENiagaraPreviewGridResetMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraPreviewGridResetMode {
    #[default]
    Never,
    Individual,
    All,
}

/// Typed preview parameter value written to a preview Niagara component.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ENiagaraPreviewParamValue {
    Int(i32),
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Color([f32; 4]),
}

/// Interpolating preview axis variants matching `UNiagaraPreviewAxis_InterpParam*`.
#[derive(Clone, Debug, PartialEq)]
pub enum ENiagaraPreviewAxis {
    InterpParamInt32 {
        param: String,
        count: i32,
        min: i32,
        max: i32,
    },
    InterpParamFloat {
        param: String,
        count: i32,
        min: f32,
        max: f32,
    },
    InterpParamVector2D {
        param: String,
        count: i32,
        min: [f32; 2],
        max: [f32; 2],
    },
    InterpParamVector {
        param: String,
        count: i32,
        min: [f32; 3],
        max: [f32; 3],
    },
    InterpParamVector4 {
        param: String,
        count: i32,
        min: [f32; 4],
        max: [f32; 4],
    },
    InterpParamLinearColor {
        param: String,
        count: i32,
        min: [f32; 4],
        max: [f32; 4],
    },
}

impl ENiagaraPreviewAxis {
    /// Return number of preview samples along this axis matching `UNiagaraPreviewAxis::Num`.
    pub fn num(&self) -> usize {
        let count = match self {
            Self::InterpParamInt32 { count, .. }
            | Self::InterpParamFloat { count, .. }
            | Self::InterpParamVector2D { count, .. }
            | Self::InterpParamVector { count, .. }
            | Self::InterpParamVector4 { count, .. }
            | Self::InterpParamLinearColor { count, .. } => *count,
        };
        count.max(0) as usize
    }

    /// Apply interpolated parameter value to `cell` and return formatted label matching `ApplyToPreview_Implementation`.
    pub fn apply_to_preview(&self, cell: &mut FNiagaraPreviewCell, preview_index: usize) -> String {
        let count = self.num();
        let interp = if count > 1 {
            preview_index as f32 / (count - 1) as f32
        } else {
            1.0
        };
        match self {
            Self::InterpParamInt32 {
                param, min, max, ..
            } => {
                let val = (*min as f32 + (*max - *min) as f32 * interp) as i32;
                cell.params
                    .insert(param.clone(), ENiagaraPreviewParamValue::Int(val));
                format!("{param} = {val}")
            }
            Self::InterpParamFloat {
                param, min, max, ..
            } => {
                let val = min + (max - min) * interp;
                cell.params
                    .insert(param.clone(), ENiagaraPreviewParamValue::Float(val));
                format!("{param} = {val}")
            }
            Self::InterpParamVector2D {
                param, min, max, ..
            } => {
                let val = [
                    min[0] + (max[0] - min[0]) * interp,
                    min[1] + (max[1] - min[1]) * interp,
                ];
                cell.params
                    .insert(param.clone(), ENiagaraPreviewParamValue::Vec2(val));
                format!("{param} = {{{}, {}}}", val[0], val[1])
            }
            Self::InterpParamVector {
                param, min, max, ..
            } => {
                let val = [
                    min[0] + (max[0] - min[0]) * interp,
                    min[1] + (max[1] - min[1]) * interp,
                    min[2] + (max[2] - min[2]) * interp,
                ];
                cell.params
                    .insert(param.clone(), ENiagaraPreviewParamValue::Vec3(val));
                format!("{param} = {{{}, {}, {}}}", val[0], val[1], val[2])
            }
            Self::InterpParamVector4 {
                param, min, max, ..
            } => {
                let val = [
                    min[0] + (max[0] - min[0]) * interp,
                    min[1] + (max[1] - min[1]) * interp,
                    min[2] + (max[2] - min[2]) * interp,
                    min[3] + (max[3] - min[3]) * interp,
                ];
                cell.params
                    .insert(param.clone(), ENiagaraPreviewParamValue::Vec4(val));
                format!(
                    "{param} = {{{}, {}, {}, {}}}",
                    val[0], val[1], val[2], val[3]
                )
            }
            Self::InterpParamLinearColor {
                param, min, max, ..
            } => {
                let val = [
                    min[0] + (max[0] - min[0]) * interp,
                    min[1] + (max[1] - min[1]) * interp,
                    min[2] + (max[2] - min[2]) * interp,
                    min[3] + (max[3] - min[3]) * interp,
                ];
                cell.params
                    .insert(param.clone(), ENiagaraPreviewParamValue::Color(val));
                format!(
                    "{param} = {{{}, {}, {}, {}}}",
                    val[0], val[1], val[2], val[3]
                )
            }
        }
    }
}

/// Spawned preview actor/component cell in `ANiagaraPreviewGrid`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraPreviewCell {
    pub name: String,
    pub system_name: String,
    pub relative_location: [f32; 3],
    pub active: bool,
    pub paused: bool,
    pub activations: u32,
    pub label_x: String,
    pub label_y: String,
    pub params: HashMap<String, ENiagaraPreviewParamValue>,
}

/// 2D parameter-sweep preview actor matching UE `ANiagaraPreviewGrid`.
#[derive(Clone, Debug)]
pub struct ANiagaraPreviewGrid {
    pub name: String,
    pub system_name: Option<String>,
    pub reset_mode: ENiagaraPreviewGridResetMode,
    pub preview_axis_x: Option<ENiagaraPreviewAxis>,
    pub preview_axis_y: Option<ENiagaraPreviewAxis>,
    pub has_preview_class: bool,
    pub spacing_x: f32,
    pub spacing_y: f32,
    pub num_x: usize,
    pub num_y: usize,
    pub preview_dirty: bool,
    pub actor_tick_enabled: bool,
    pub cells: Vec<FNiagaraPreviewCell>,
}

impl Default for ANiagaraPreviewGrid {
    /// Construct a default preview grid with UE 6 `SpacingX = SpacingY = 250.0`.
    fn default() -> Self {
        Self {
            name: "NiagaraPreviewGrid".to_string(),
            system_name: None,
            reset_mode: ENiagaraPreviewGridResetMode::Never,
            preview_axis_x: None,
            preview_axis_y: None,
            has_preview_class: true,
            spacing_x: 250.0,
            spacing_y: 250.0,
            num_x: 0,
            num_y: 0,
            preview_dirty: true,
            actor_tick_enabled: true,
            cells: Vec::new(),
        }
    }
}

impl ANiagaraPreviewGrid {
    /// Compute flat cell index matching `ANiagaraPreviewGrid::PreviewIndex`.
    pub fn preview_index(&self, x: usize, y: usize) -> usize {
        x * self.num_y + y
    }

    /// Destroy all preview cells and reset dimensions matching `DestroyPreviews`.
    pub fn destroy_previews(&mut self) {
        self.cells.clear();
        self.num_x = 0;
        self.num_y = 0;
    }

    /// Generate `NumX * NumY` positioned preview cells matching `GeneratePreviews`.
    pub fn generate_previews(&mut self) {
        self.destroy_previews();
        let (Some(system), Some(axis_x), Some(axis_y)) = (
            self.system_name.as_ref(),
            self.preview_axis_x.as_ref(),
            self.preview_axis_y.as_ref(),
        ) else {
            return;
        };
        if !self.has_preview_class {
            return;
        }
        self.num_x = axis_x.num();
        self.num_y = axis_y.num();
        if self.num_x == 0 || self.num_y == 0 {
            return;
        }
        self.cells = vec![FNiagaraPreviewCell::default(); self.num_x * self.num_y];
        for x in 0..self.num_x {
            for y in 0..self.num_y {
                let idx = self.preview_index(x, y);
                self.cells[idx] = FNiagaraPreviewCell {
                    name: format!("{}[{x}][{y}]", self.name),
                    system_name: system.clone(),
                    relative_location: [self.spacing_x * x as f32, self.spacing_y * y as f32, 0.0],
                    active: true,
                    paused: false,
                    activations: 1,
                    label_x: String::new(),
                    label_y: String::new(),
                    params: HashMap::new(),
                };
            }
        }
    }

    /// Apply axes and activate all preview cells matching `ActivatePreviews`.
    pub fn activate_previews(&mut self) {
        if self.preview_dirty {
            self.preview_dirty = false;
            self.generate_previews();
        }
        let (Some(axis_x), Some(axis_y)) =
            (self.preview_axis_x.clone(), self.preview_axis_y.clone())
        else {
            return;
        };
        for x in 0..self.num_x {
            for y in 0..self.num_y {
                let idx = self.preview_index(x, y);
                let cell = &mut self.cells[idx];
                cell.label_x = axis_x.apply_to_preview(cell, x);
                cell.label_y = axis_y.apply_to_preview(cell, y);
                cell.active = true;
                cell.activations += 1;
            }
        }
    }

    /// Deactivate all preview cells matching `DeactivatePreviews`.
    pub fn deactivate_previews(&mut self) {
        for cell in &mut self.cells {
            cell.active = false;
        }
    }

    /// Pause or unpause all preview cells and toggle actor tick matching `SetPaused`.
    pub fn set_paused(&mut self, paused: bool) {
        for cell in &mut self.cells {
            cell.paused = paused;
        }
        self.actor_tick_enabled = !paused;
    }

    /// Regenerate when dirty and tick previews matching `TickActor`.
    pub fn tick_actor(&mut self) {
        if self.preview_dirty {
            self.preview_dirty = false;
            self.generate_previews();
        }
        self.tick_previews();
    }

    /// Re-trigger inactive cells according to `ResetMode` and refresh axis labels matching `TickPreviews`.
    pub fn tick_previews(&mut self) {
        let (Some(axis_x), Some(axis_y)) =
            (self.preview_axis_x.clone(), self.preview_axis_y.clone())
        else {
            return;
        };
        if self.system_name.is_none() {
            return;
        }
        let mut all_inactive = true;
        for x in 0..self.num_x {
            for y in 0..self.num_y {
                let idx = self.preview_index(x, y);
                let cell = &mut self.cells[idx];
                if !cell.active {
                    if self.reset_mode == ENiagaraPreviewGridResetMode::Individual {
                        cell.active = true;
                        cell.activations += 1;
                    }
                } else {
                    all_inactive = false;
                }
                cell.label_x = axis_x.apply_to_preview(cell, x);
                cell.label_y = axis_y.apply_to_preview(cell, y);
            }
        }
        if all_inactive && self.reset_mode == ENiagaraPreviewGridResetMode::All {
            self.activate_previews();
        }
    }
}
