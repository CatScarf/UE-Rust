use crate::niagara_system_render_data::ENiagaraFeatureLevel;
use hashbrown::HashMap;

/// Number of `u32` words per GPU debug line matching `NiagaraGpuComputeDebugLocal::NumUintsPerLine`.
pub const NUM_UINTS_PER_LINE: u32 = 7;

/// CVar configuration matching `GNiagaraGpuComputeDebug_*` in `NiagaraGpuComputeDebug.cpp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraGpuComputeDebugCVars {
    pub min_texture_height: i32,
    pub max_texture_height: i32,
    pub max_line_instances: u32,
    pub draw_debug_enabled: bool,
    pub max_view_dimension_for_typed_buffer: u64,
}

impl Default for FNiagaraGpuComputeDebugCVars {
    /// Construct UE 6 default GPU compute debug CVar settings.
    fn default() -> Self {
        Self {
            min_texture_height: 128,
            max_texture_height: 128,
            max_line_instances: 4096,
            draw_debug_enabled: true,
            max_view_dimension_for_typed_buffer: 1u64 << 27,
        }
    }
}

/// GPU debug line segment matching `FNiagaraSimulationDebugDrawData::FGpuLine` (28 bytes / 7 u32s).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraDebugGpuLine {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub packed_color: u32,
}

/// Per-system debug line draw buffers matching `FNiagaraSimulationDebugDrawData`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSimulationDebugDrawData {
    pub requires_update: bool,
    pub gpu_line_max_instances: u32,
    pub gpu_line_indirect_args: [u32; 4],
    pub gpu_line_vertex_uints: u32,
    pub static_lines: Vec<FNiagaraDebugGpuLine>,
    pub static_line_count: usize,
    pub uploaded_static_lines: Vec<FNiagaraDebugGpuLine>,
}

/// Source texture description used when registering a visualize entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraDebugTextureDesc {
    pub size: [i32; 3],
    pub format_id: u32,
    pub num_mips: u32,
    pub array_size: u32,
    pub is_cube: bool,
}

/// Watched texture visualization entry matching `FNiagaraVisualizeTexture`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraVisualizeTexture {
    pub system_instance_id: u64,
    pub source_name: String,
    pub desc: FNiagaraDebugTextureDesc,
    pub num_texture_attributes: [i32; 4],
    pub attributes_to_visualize: [i32; 4],
    pub preview_display_range: [f32; 2],
    pub allocated_copy_count: u32,
    pub last_copied_slices: u32,
}

/// Computed screen overlay placement for one visualized texture in `DrawDebug`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FDebugTexturePlacement {
    pub source_name: String,
    pub system_name: String,
    pub texture_y: i32,
    pub label_y: i32,
    pub display_height: i32,
    pub label_text: String,
}

/// GPU compute debug texture/line visualizer matching UE `FNiagaraGpuComputeDebug`.
#[derive(Clone, Debug)]
pub struct FNiagaraGpuComputeDebug {
    pub feature_level: ENiagaraFeatureLevel,
    pub cvars: FNiagaraGpuComputeDebugCVars,
    pub tick_counter: u32,
    pub system_instances_to_watch: HashMap<u64, String>,
    pub visualize_textures: Vec<FNiagaraVisualizeTexture>,
    pub debug_draw_buffers: HashMap<u64, FNiagaraSimulationDebugDrawData>,
}

impl FNiagaraGpuComputeDebug {
    /// Construct a GPU compute debug manager for `feature_level`.
    pub fn new(feature_level: ENiagaraFeatureLevel) -> Self {
        Self {
            feature_level,
            cvars: FNiagaraGpuComputeDebugCVars::default(),
            tick_counter: 0,
            system_instances_to_watch: HashMap::new(),
            visualize_textures: Vec::new(),
            debug_draw_buffers: HashMap::new(),
        }
    }

    /// Upload queued static lines and clear GPU indirect line args matching `Tick`.
    pub fn tick(&mut self) {
        for draw_data in self.debug_draw_buffers.values_mut() {
            if !draw_data.requires_update {
                continue;
            }
            draw_data.requires_update = false;
            if draw_data.gpu_line_max_instances > 0 {
                draw_data.gpu_line_indirect_args = [2, 0, 0, 0];
            }
            draw_data.static_line_count = draw_data.static_lines.len();
            if draw_data.static_line_count > 0 {
                draw_data.uploaded_static_lines = std::mem::take(&mut draw_data.static_lines);
            } else {
                draw_data.uploaded_static_lines.clear();
            }
        }
    }

    /// Begin watching a system instance for texture visualization matching `AddSystemInstance`.
    pub fn add_system_instance(&mut self, system_instance_id: u64, system_name: impl Into<String>) {
        self.system_instances_to_watch
            .insert(system_instance_id, system_name.into());
    }

    /// Stop watching a system instance and discard its visualize textures matching `RemoveSystemInstance`.
    pub fn remove_system_instance(&mut self, system_instance_id: u64) {
        self.system_instances_to_watch.remove(&system_instance_id);
        self.visualize_textures
            .retain(|t| t.system_instance_id != system_instance_id);
    }

    /// Remove textures and debug draw buffers on system deallocation matching `OnSystemDeallocated`.
    pub fn on_system_deallocated(&mut self, system_instance_id: u64) {
        self.visualize_textures
            .retain(|t| t.system_instance_id != system_instance_id);
        self.debug_draw_buffers.remove(&system_instance_id);
    }

    /// Register or update a visualized texture with no attribute tiling matching `AddTexture`.
    pub fn add_texture(
        &mut self,
        system_instance_id: u64,
        source_name: &str,
        desc: FNiagaraDebugTextureDesc,
        preview_display_range: [f32; 2],
    ) {
        self.add_attribute_texture(
            system_instance_id,
            source_name,
            desc,
            [0, 0, 0, 0],
            [-1, -1, -1, -1],
            preview_display_range,
        );
    }

    /// Register or update an attribute-tiled visualized texture matching `AddAttributeTexture`.
    pub fn add_attribute_texture(
        &mut self,
        system_instance_id: u64,
        source_name: &str,
        desc: FNiagaraDebugTextureDesc,
        num_texture_attributes: [i32; 4],
        attribute_indices: [i32; 4],
        preview_display_range: [f32; 2],
    ) {
        if !self
            .system_instances_to_watch
            .contains_key(&system_instance_id)
            || source_name.is_empty()
        {
            return;
        }

        let copy_slices = if desc.is_cube { 6 } else { desc.array_size };
        if let Some(entry) = self
            .visualize_textures
            .iter_mut()
            .find(|t| t.system_instance_id == system_instance_id && t.source_name == source_name)
        {
            let needs_recreate = entry.desc.size != desc.size
                || entry.desc.format_id != desc.format_id
                || entry.desc.num_mips != desc.num_mips
                || entry.desc.array_size != desc.array_size;
            if needs_recreate {
                entry.desc = desc;
                entry.allocated_copy_count += 1;
            }
            entry.num_texture_attributes = num_texture_attributes;
            entry.attributes_to_visualize = attribute_indices;
            entry.preview_display_range = preview_display_range;
            entry.last_copied_slices = copy_slices;
        } else {
            self.visualize_textures.push(FNiagaraVisualizeTexture {
                system_instance_id,
                source_name: source_name.to_string(),
                desc,
                num_texture_attributes,
                attributes_to_visualize: attribute_indices,
                preview_display_range,
                allocated_copy_count: 1,
                last_copied_slices: copy_slices,
            });
        }
    }

    /// Ensure debug draw buffers are allocated with monotonic max line count matching `GetSimulationDebugDrawData`.
    pub fn get_simulation_debug_draw_data(
        &mut self,
        system_instance_id: u64,
        override_max_debug_lines: u32,
    ) -> &mut FNiagaraSimulationDebugDrawData {
        let max_possible = (self.cvars.max_view_dimension_for_typed_buffer
            / u64::from(NUM_UINTS_PER_LINE))
        .min(u64::from(u32::MAX >> 1)) as u32;
        let requested = if override_max_debug_lines > 0 {
            override_max_debug_lines
        } else {
            self.cvars.max_line_instances
        };

        let draw_data = self
            .debug_draw_buffers
            .entry(system_instance_id)
            .or_default();
        let target = draw_data
            .gpu_line_max_instances
            .max(requested)
            .min(max_possible);
        if draw_data.gpu_line_max_instances != target {
            draw_data.gpu_line_max_instances = target;
            if target > 0 {
                draw_data.gpu_line_vertex_uints = NUM_UINTS_PER_LINE.saturating_mul(target);
                draw_data.gpu_line_indirect_args = [2, 0, 0, 0];
            } else {
                draw_data.gpu_line_vertex_uints = 0;
                draw_data.gpu_line_indirect_args = [0, 0, 0, 0];
            }
        }
        draw_data
    }

    /// Return true when debug overlays should be rendered matching `ShouldDrawDebug`.
    pub fn should_draw_debug(&self) -> bool {
        self.cvars.draw_debug_enabled && !self.visualize_textures.is_empty()
    }

    /// Compute bottom-up screen overlay layout and advance `tick_counter` matching `DrawDebug`.
    pub fn draw_debug_layout(
        &mut self,
        view_height: i32,
        font_height: i32,
    ) -> Vec<FDebugTexturePlacement> {
        if !self.should_draw_debug() {
            return Vec::new();
        }
        self.tick_counter = self.tick_counter.wrapping_add(1);

        let mut cursor_y = view_height - 10;
        let display_min = self.cvars.min_texture_height.max(0);
        let display_max = if self.cvars.max_texture_height > 0 {
            self.cvars.max_texture_height
        } else {
            i32::MAX
        };

        let mut placements = Vec::with_capacity(self.visualize_textures.len());
        for entry in &self.visualize_textures {
            let mut tex_h = entry.desc.size[1];
            if entry.num_texture_attributes[0] > 0 && entry.num_texture_attributes[1] > 0 {
                tex_h /= entry.num_texture_attributes[1];
            }
            let display_height = tex_h.clamp(display_min, display_max);
            cursor_y -= display_height;
            let texture_y = cursor_y;
            cursor_y -= font_height;
            let label_y = cursor_y;
            let system_name = self
                .system_instances_to_watch
                .get(&entry.system_instance_id)
                .cloned()
                .unwrap_or_default();
            let label_text = format!(
                "DataInterface: {}, System: {}",
                entry.source_name, system_name
            );
            placements.push(FDebugTexturePlacement {
                source_name: entry.source_name.clone(),
                system_name,
                texture_y,
                label_y,
                display_height,
                label_text,
            });
            cursor_y -= 1;
        }
        placements
    }
}
