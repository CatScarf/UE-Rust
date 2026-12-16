use crate::compiled_data::{
    ENiagaraSimTarget, FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use crate::dataset::{FNiagaraDataBuffer, FNiagaraDataSet};

/// Attribute capture policy matching UE `ENiagaraSimCacheAttributeCaptureMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraSimCacheAttributeCaptureMode {
    #[default]
    All,
    RenderingOnly,
    ExplicitAttributes,
}

/// Parameters controlling how a `UNiagaraSimCache` captures frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraSimCacheCreateParameters {
    pub attribute_capture_mode: ENiagaraSimCacheAttributeCaptureMode,
    pub b_allow_rebasing: bool,
    pub b_allow_data_interface_caching: bool,
    pub b_allow_interpolation: bool,
    pub b_interpolate_all_types: bool,
    pub b_allow_velocity_extrapolation: bool,
    pub b_allow_serialize_large_cache: bool,
    pub b_include_debug_data: bool,
    pub rebase_include_attributes: Vec<String>,
    pub rebase_exclude_attributes: Vec<String>,
    pub interpolation_include_attributes: Vec<String>,
    pub interpolation_exclude_attributes: Vec<String>,
    pub explicit_capture_attributes: Vec<String>,
}

impl Default for FNiagaraSimCacheCreateParameters {
    /// Construct default capture parameters matching UE 6 `FNiagaraSimCacheCreateParameters`.
    fn default() -> Self {
        Self {
            attribute_capture_mode: ENiagaraSimCacheAttributeCaptureMode::All,
            b_allow_rebasing: true,
            b_allow_data_interface_caching: true,
            b_allow_interpolation: false,
            b_interpolate_all_types: true,
            b_allow_velocity_extrapolation: false,
            b_allow_serialize_large_cache: true,
            b_include_debug_data: false,
            rebase_include_attributes: Vec::new(),
            rebase_exclude_attributes: Vec::new(),
            interpolation_include_attributes: Vec::new(),
            interpolation_exclude_attributes: Vec::new(),
            explicit_capture_attributes: Vec::new(),
        }
    }
}

impl FNiagaraSimCacheCreateParameters {
    /// Construct debug capture parameters capturing all attributes and debug metadata.
    pub fn create_for_debugging() -> Self {
        Self {
            attribute_capture_mode: ENiagaraSimCacheAttributeCaptureMode::All,
            b_include_debug_data: true,
            ..Default::default()
        }
    }
}

/// Variable component offsets stored in a `FNiagaraSimCacheDataBuffersLayout`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimCacheVariable {
    pub variable: FNiagaraVariableBase,
    pub float_offset: u16,
    pub float_count: u16,
    pub half_offset: u16,
    pub half_count: u16,
    pub int32_offset: u16,
    pub int32_count: u16,
}

/// Axis-aligned bounding box stored per cached system or emitter frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimCacheBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub is_valid: bool,
}

impl Default for FSimCacheBox {
    /// Create an invalid empty bounding box.
    fn default() -> Self {
        Self {
            min: [0.0; 3],
            max: [0.0; 3],
            is_valid: false,
        }
    }
}

/// Rigid translation/scale transform used for frame capture and rebasing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimCacheTransform {
    pub translation: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for FSimCacheTransform {
    /// Return the identity transform.
    fn default() -> Self {
        Self {
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

/// Cached layout describing float, half, and int32 component planes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimCacheDataBuffersLayout {
    pub layout_name: String,
    pub sim_target: ENiagaraSimTarget,
    pub variables: Vec<FNiagaraSimCacheVariable>,
    pub float_count: u16,
    pub half_count: u16,
    pub int32_count: u16,
    pub b_local_space: bool,
    pub b_allow_interpolation: bool,
    pub b_allow_velocity_extrapolation: bool,
    pub rebase_variable_names: Vec<String>,
    pub interp_variable_names: Vec<String>,
}

impl FNiagaraSimCacheDataBuffersLayout {
    /// Build a sim-cache layout from a compiled dataset and create parameters.
    pub fn from_compiled_data(
        layout_name: impl Into<String>,
        compiled: &FNiagaraDataSetCompiledData,
        params: &FNiagaraSimCacheCreateParameters,
        b_local_space: bool,
    ) -> Self {
        let mut variables = Vec::new();
        let mut float_cursor: u16 = 0;
        let mut half_cursor: u16 = 0;
        let mut int32_cursor: u16 = 0;
        let mut rebase_variable_names = Vec::new();
        let mut interp_variable_names = Vec::new();

        for (var, layout) in compiled
            .variables
            .iter()
            .zip(compiled.variable_layouts.iter())
        {
            if params.attribute_capture_mode
                == ENiagaraSimCacheAttributeCaptureMode::ExplicitAttributes
                && !params.explicit_capture_attributes.contains(&var.name)
            {
                continue;
            }
            let fc = layout.get_num_float_components() as u16;
            let hc = layout.get_num_half_components() as u16;
            let ic = layout.get_num_int32_components() as u16;
            let entry = FNiagaraSimCacheVariable {
                variable: var.clone(),
                float_offset: if fc > 0 { float_cursor } else { u16::MAX },
                float_count: fc,
                half_offset: if hc > 0 { half_cursor } else { u16::MAX },
                half_count: hc,
                int32_offset: if ic > 0 { int32_cursor } else { u16::MAX },
                int32_count: ic,
            };
            float_cursor = float_cursor.saturating_add(fc);
            half_cursor = half_cursor.saturating_add(hc);
            int32_cursor = int32_cursor.saturating_add(ic);

            if params.b_allow_rebasing
                && !b_local_space
                && !params.rebase_exclude_attributes.contains(&var.name)
                && (var.name == "Position" || params.rebase_include_attributes.contains(&var.name))
            {
                rebase_variable_names.push(var.name.clone());
            }
            if params.b_allow_interpolation
                && fc > 0
                && !params.interpolation_exclude_attributes.contains(&var.name)
                && (params.b_interpolate_all_types
                    || var.name == "Position"
                    || params.interpolation_include_attributes.contains(&var.name))
            {
                interp_variable_names.push(var.name.clone());
            }
            variables.push(entry);
        }

        Self {
            layout_name: layout_name.into(),
            sim_target: compiled.sim_target,
            variables,
            float_count: float_cursor,
            half_count: half_cursor,
            int32_count: int32_cursor,
            b_local_space,
            b_allow_interpolation: params.b_allow_interpolation,
            b_allow_velocity_extrapolation: params.b_allow_velocity_extrapolation,
            rebase_variable_names,
            interp_variable_names,
        }
    }

    /// Find a cached variable descriptor by name.
    pub fn find_variable(&self, name: &str) -> Option<&FNiagaraSimCacheVariable> {
        self.variables.iter().find(|v| v.variable.name == name)
    }
}

/// Captured SoA data planes for one system or emitter at one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimCacheDataBuffers {
    pub num_instances: u32,
    pub id_acquire_tag: u32,
    pub id_to_index_table: Vec<i32>,
    pub float_data: Vec<u32>,
    pub half_data: Vec<u16>,
    pub int32_data: Vec<u32>,
    pub interp_mapping: Vec<u32>,
}

impl FNiagaraSimCacheDataBuffers {
    /// Capture live SoA buffers from `source` according to `layout`.
    pub fn capture_from_buffer(
        source: &FNiagaraDataBuffer,
        compiled: &FNiagaraDataSetCompiledData,
        layout: &FNiagaraSimCacheDataBuffersLayout,
    ) -> Self {
        let num = source.get_num_instances() as usize;
        let mut float_data = vec![0u32; usize::from(layout.float_count) * num];
        let mut half_data = vec![0u16; usize::from(layout.half_count) * num];
        let mut int32_data = vec![0u32; usize::from(layout.int32_count) * num];

        for cached_var in &layout.variables {
            let Some(src_idx) = compiled
                .variables
                .iter()
                .position(|v| v.name == cached_var.variable.name)
            else {
                continue;
            };
            let src_layout = compiled.variable_layouts[src_idx];
            for c in 0..usize::from(cached_var.float_count) {
                let src_comp = src_layout.get_float_component_start() as usize + c;
                let dst_plane = (usize::from(cached_var.float_offset) + c) * num;
                if let Some(plane) = source.get_float_component(src_comp) {
                    let len = num.min(plane.len());
                    float_data[dst_plane..dst_plane + len].copy_from_slice(&plane[..len]);
                }
            }
            for c in 0..usize::from(cached_var.half_count) {
                let src_comp = src_layout.get_half_component_start() as usize + c;
                let dst_plane = (usize::from(cached_var.half_offset) + c) * num;
                if let Some(plane) = source.get_half_component(src_comp) {
                    let len = num.min(plane.len());
                    for (dst, &bits) in half_data[dst_plane..dst_plane + len]
                        .iter_mut()
                        .zip(plane[..len].iter())
                    {
                        *dst = (bits & 0xffff) as u16;
                    }
                }
            }
            for c in 0..usize::from(cached_var.int32_count) {
                let src_comp = src_layout.get_int32_component_start() as usize + c;
                let dst_plane = (usize::from(cached_var.int32_offset) + c) * num;
                if let Some(plane) = source.get_int32_component(src_comp) {
                    let len = num.min(plane.len());
                    int32_data[dst_plane..dst_plane + len].copy_from_slice(&plane[..len]);
                }
            }
        }

        Self {
            num_instances: source.get_num_instances(),
            id_acquire_tag: source.get_id_acquire_tag().max(0) as u32,
            id_to_index_table: source.get_id_table().to_vec(),
            float_data,
            half_data,
            int32_data,
            interp_mapping: (0..source.get_num_instances()).collect(),
        }
    }

    /// Read one float component value for `(plane, instance)`.
    pub fn read_float(&self, plane: usize, instance: usize) -> Option<f32> {
        let num = self.num_instances as usize;
        if instance >= num {
            return None;
        }
        self.float_data
            .get(plane * num + instance)
            .map(|&bits| f32::from_bits(bits))
    }

    /// Serialize buffer planes into a portable little-endian byte stream.
    pub fn serialize(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.num_instances.to_le_bytes());
        out.extend_from_slice(&self.id_acquire_tag.to_le_bytes());
        write_u32_vec(out, &self.float_data);
        out.extend_from_slice(&(self.half_data.len() as u32).to_le_bytes());
        for &v in &self.half_data {
            out.extend_from_slice(&v.to_le_bytes());
        }
        write_u32_vec(out, &self.int32_data);
        out.extend_from_slice(&(self.id_to_index_table.len() as u32).to_le_bytes());
        for &v in &self.id_to_index_table {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }

    /// Deserialize buffer planes from a little-endian byte cursor.
    pub fn deserialize(cursor: &mut ByteReader<'_>) -> Result<Self, String> {
        let num_instances = cursor.read_u32()?;
        let id_acquire_tag = cursor.read_u32()?;
        let float_data = cursor.read_u32_vec()?;
        let half_len = cursor.read_u32()? as usize;
        let mut half_data = Vec::with_capacity(half_len);
        for _ in 0..half_len {
            half_data.push(cursor.read_u16()?);
        }
        let int32_data = cursor.read_u32_vec()?;
        let id_len = cursor.read_u32()? as usize;
        let mut id_to_index_table = Vec::with_capacity(id_len);
        for _ in 0..id_len {
            id_to_index_table.push(cursor.read_i32()?);
        }
        Ok(Self {
            num_instances,
            id_acquire_tag,
            id_to_index_table,
            float_data,
            half_data,
            int32_data,
            interp_mapping: (0..num_instances).collect(),
        })
    }
}

/// Cached emitter particle state for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSimCacheEmitterFrame {
    pub local_bounds: FSimCacheBox,
    pub total_spawned_particles: i32,
    pub particle_data_buffers: FNiagaraSimCacheDataBuffers,
}

/// Cached system state for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSimCacheSystemFrame {
    pub local_bounds: FSimCacheBox,
    pub system_data_buffers: FNiagaraSimCacheDataBuffers,
}

/// Complete cached simulation snapshot for a single frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSimCacheFrame {
    pub local_to_world: FSimCacheTransform,
    pub lwc_tile: [f32; 3],
    pub simulation_age: f32,
    pub simulation_tick_count: i32,
    pub system_data: FNiagaraSimCacheSystemFrame,
    pub emitter_data: Vec<FNiagaraSimCacheEmitterFrame>,
}

/// Niagara simulation cache asset storing multi-frame particle snapshots and playback.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraSimCache {
    pub system_name: String,
    pub start_seconds: f32,
    pub duration_seconds: f32,
    pub create_parameters: FNiagaraSimCacheCreateParameters,
    pub system_layout: FNiagaraSimCacheDataBuffersLayout,
    pub emitter_layouts: Vec<FNiagaraSimCacheDataBuffersLayout>,
    pub cache_frames: Vec<FNiagaraSimCacheFrame>,
}

impl UNiagaraSimCache {
    /// Begin a new cache capture session for `system_name`.
    pub fn begin_write(
        &mut self,
        system_name: impl Into<String>,
        params: FNiagaraSimCacheCreateParameters,
        system_compiled: Option<&FNiagaraDataSetCompiledData>,
        emitter_specs: &[(&str, &FNiagaraDataSetCompiledData, bool)],
    ) {
        self.system_name = system_name.into();
        self.create_parameters = params.clone();
        self.start_seconds = 0.0;
        self.duration_seconds = 0.0;
        self.cache_frames.clear();
        self.system_layout = match system_compiled {
            Some(c) => {
                FNiagaraSimCacheDataBuffersLayout::from_compiled_data("System", c, &params, true)
            }
            None => FNiagaraSimCacheDataBuffersLayout::default(),
        };
        self.emitter_layouts = emitter_specs
            .iter()
            .map(|(name, compiled, local_space)| {
                FNiagaraSimCacheDataBuffersLayout::from_compiled_data(
                    *name,
                    compiled,
                    &params,
                    *local_space,
                )
            })
            .collect();
    }

    /// Capture one frame of emitter datasets into the simulation cache.
    pub fn write_frame(
        &mut self,
        simulation_age: f32,
        tick_count: i32,
        local_to_world: FSimCacheTransform,
        emitter_datasets: &[&FNiagaraDataSet],
    ) -> Result<usize, String> {
        if emitter_datasets.len() != self.emitter_layouts.len() {
            return Err(format!(
                "Emitter dataset count {} does not match layout count {}",
                emitter_datasets.len(),
                self.emitter_layouts.len()
            ));
        }
        if self.cache_frames.is_empty() {
            self.start_seconds = simulation_age;
        }
        self.duration_seconds = (simulation_age - self.start_seconds).max(0.0);

        let mut emitter_data = Vec::with_capacity(emitter_datasets.len());
        for (ds, layout) in emitter_datasets.iter().zip(self.emitter_layouts.iter()) {
            let compiled = ds.get_compiled_data();
            let buffers = match ds.get_current_data() {
                Some(buf) => {
                    FNiagaraSimCacheDataBuffers::capture_from_buffer(buf, compiled, layout)
                }
                None => FNiagaraSimCacheDataBuffers::default(),
            };
            let total_spawned = ds
                .get_current_data()
                .map_or(0, |b| b.get_num_spawned_instances() as i32);
            emitter_data.push(FNiagaraSimCacheEmitterFrame {
                local_bounds: FSimCacheBox::default(),
                total_spawned_particles: total_spawned,
                particle_data_buffers: buffers,
            });
        }

        let frame_idx = self.cache_frames.len();
        self.cache_frames.push(FNiagaraSimCacheFrame {
            local_to_world,
            lwc_tile: [0.0; 3],
            simulation_age,
            simulation_tick_count: tick_count,
            system_data: FNiagaraSimCacheSystemFrame::default(),
            emitter_data,
        });
        Ok(frame_idx)
    }

    /// Return the number of captured frames in this cache.
    pub fn get_num_frames(&self) -> usize {
        self.cache_frames.len()
    }

    /// Return whether the cache holds at least one captured frame.
    pub fn is_cache_valid(&self) -> bool {
        !self.cache_frames.is_empty()
    }

    /// Return the number of captured emitters.
    pub fn get_num_emitters(&self) -> usize {
        self.emitter_layouts.len()
    }

    /// Playback cached emitter data at fractional `frame_index` into `dest_dataset`.
    pub fn read_emitter_frame_into_dataset(
        &self,
        emitter_index: usize,
        frame_index: f32,
        playback_transform: FSimCacheTransform,
        dest_dataset: &mut FNiagaraDataSet,
    ) -> Result<u32, String> {
        let layout = self
            .emitter_layouts
            .get(emitter_index)
            .ok_or_else(|| format!("Emitter index {emitter_index} out of bounds"))?;
        if self.cache_frames.is_empty() {
            return Err("SimCache contains no frames".to_string());
        }
        let max_idx = (self.cache_frames.len() - 1) as f32;
        let clamped = frame_index.clamp(0.0, max_idx);
        let idx_a = clamped.floor() as usize;
        let idx_b = (idx_a + 1).min(self.cache_frames.len() - 1);
        let frac = clamped - idx_a as f32;

        let frame_a = &self.cache_frames[idx_a];
        let frame_b = &self.cache_frames[idx_b];
        let buf_a = &frame_a.emitter_data[emitter_index].particle_data_buffers;
        let buf_b = &frame_b.emitter_data[emitter_index].particle_data_buffers;
        let num = buf_a.num_instances;

        dest_dataset.begin_simulate(false)?;
        dest_dataset.allocate(num as i32, false)?;
        let compiled = dest_dataset.get_compiled_data().clone();
        if let Some(dst) = dest_dataset.get_destination_data_mut() {
            dst.set_num_instances(num);
            dst.set_id_acquire_tag(buf_a.id_acquire_tag as i32);
            *dst.get_id_table_mut() = buf_a.id_to_index_table.clone();

            let rebase_delta = [
                playback_transform.translation[0] - frame_a.local_to_world.translation[0],
                playback_transform.translation[1] - frame_a.local_to_world.translation[1],
                playback_transform.translation[2] - frame_a.local_to_world.translation[2],
            ];
            let can_interp =
                layout.b_allow_interpolation && frac > 0.0 && buf_b.num_instances == num;

            for cached_var in &layout.variables {
                let Some(dst_idx) = compiled
                    .variables
                    .iter()
                    .position(|v| v.name == cached_var.variable.name)
                else {
                    continue;
                };
                let dst_layout = compiled.variable_layouts[dst_idx];
                let should_rebase = layout
                    .rebase_variable_names
                    .contains(&cached_var.variable.name);
                let should_interp = can_interp
                    && layout
                        .interp_variable_names
                        .contains(&cached_var.variable.name);

                for c in 0..usize::from(cached_var.float_count) {
                    let src_plane = usize::from(cached_var.float_offset) + c;
                    let dst_comp = dst_layout.get_float_component_start() as usize + c;
                    let delta = if should_rebase {
                        rebase_delta.get(c).copied().unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    if let Some(dst_plane) = dst.get_float_component_mut(dst_comp) {
                        for (inst, slot) in dst_plane.iter_mut().enumerate().take(num as usize) {
                            let a = buf_a.read_float(src_plane, inst).unwrap_or(0.0);
                            let val = if should_interp {
                                let b = buf_b.read_float(src_plane, inst).unwrap_or(a);
                                a + (b - a) * frac + delta
                            } else {
                                a + delta
                            };
                            *slot = val.to_bits();
                        }
                    }
                }
                for c in 0..usize::from(cached_var.int32_count) {
                    let src_plane = (usize::from(cached_var.int32_offset) + c) * num as usize;
                    let dst_comp = dst_layout.get_int32_component_start() as usize + c;
                    if let Some(dst_plane) = dst.get_int32_component_mut(dst_comp) {
                        let len = (num as usize).min(dst_plane.len());
                        dst_plane[..len]
                            .copy_from_slice(&buf_a.int32_data[src_plane..src_plane + len]);
                    }
                }
            }
        }
        dest_dataset.end_simulate(true)?;
        Ok(num)
    }

    /// Serialize the entire simulation cache (layouts + all frames) to bytes.
    pub fn serialize_to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"NSC1");
        write_str(&mut out, &self.system_name);
        out.extend_from_slice(&self.start_seconds.to_le_bytes());
        out.extend_from_slice(&self.duration_seconds.to_le_bytes());
        out.extend_from_slice(&(self.emitter_layouts.len() as u32).to_le_bytes());
        for layout in &self.emitter_layouts {
            write_layout(&mut out, layout);
        }
        out.extend_from_slice(&(self.cache_frames.len() as u32).to_le_bytes());
        for frame in &self.cache_frames {
            out.extend_from_slice(&frame.simulation_age.to_le_bytes());
            out.extend_from_slice(&frame.simulation_tick_count.to_le_bytes());
            for v in frame.local_to_world.translation {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for v in frame.local_to_world.scale {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&(frame.emitter_data.len() as u32).to_le_bytes());
            for em in &frame.emitter_data {
                out.extend_from_slice(&em.total_spawned_particles.to_le_bytes());
                em.particle_data_buffers.serialize(&mut out);
            }
        }
        out
    }

    /// Deserialize a simulation cache from bytes produced by `serialize_to_bytes`.
    pub fn deserialize_from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = ByteReader::new(bytes);
        let magic = reader.read_bytes(4)?;
        if magic != b"NSC1" {
            return Err("Invalid NiagaraSimCache magic header".to_string());
        }
        let system_name = reader.read_string()?;
        let start_seconds = reader.read_f32()?;
        let duration_seconds = reader.read_f32()?;
        let layout_count = reader.read_u32()? as usize;
        let mut emitter_layouts = Vec::with_capacity(layout_count);
        for _ in 0..layout_count {
            emitter_layouts.push(read_layout(&mut reader)?);
        }
        let frame_count = reader.read_u32()? as usize;
        let mut cache_frames = Vec::with_capacity(frame_count);
        for _ in 0..frame_count {
            let simulation_age = reader.read_f32()?;
            let simulation_tick_count = reader.read_i32()?;
            let translation = [reader.read_f32()?, reader.read_f32()?, reader.read_f32()?];
            let scale = [reader.read_f32()?, reader.read_f32()?, reader.read_f32()?];
            let em_count = reader.read_u32()? as usize;
            let mut emitter_data = Vec::with_capacity(em_count);
            for _ in 0..em_count {
                let total_spawned_particles = reader.read_i32()?;
                let particle_data_buffers = FNiagaraSimCacheDataBuffers::deserialize(&mut reader)?;
                emitter_data.push(FNiagaraSimCacheEmitterFrame {
                    local_bounds: FSimCacheBox::default(),
                    total_spawned_particles,
                    particle_data_buffers,
                });
            }
            cache_frames.push(FNiagaraSimCacheFrame {
                local_to_world: FSimCacheTransform { translation, scale },
                lwc_tile: [0.0; 3],
                simulation_age,
                simulation_tick_count,
                system_data: FNiagaraSimCacheSystemFrame::default(),
                emitter_data,
            });
        }
        Ok(Self {
            system_name,
            start_seconds,
            duration_seconds,
            create_parameters: FNiagaraSimCacheCreateParameters::default(),
            system_layout: FNiagaraSimCacheDataBuffersLayout::default(),
            emitter_layouts,
            cache_frames,
        })
    }
}

/// Safe bounds-checked cursor for binary deserialization.
pub struct ByteReader<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> ByteReader<'a> {
    /// Create a cursor over `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    /// Read exactly `len` bytes from the cursor.
    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| "SimCache binary offset overflow".to_string())?;
        if end > self.data.len() {
            return Err("Unexpected EOF while deserializing SimCache".to_string());
        }
        let slice = &self.data[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    /// Read a little-endian `u16`.
    pub fn read_u16(&mut self) -> Result<u16, String> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    /// Read a little-endian `u32`.
    pub fn read_u32(&mut self) -> Result<u32, String> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Read a little-endian `i32`.
    pub fn read_i32(&mut self) -> Result<i32, String> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Read a little-endian `f32`.
    pub fn read_f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    /// Read a length-prefixed UTF-8 string.
    pub fn read_string(&mut self) -> Result<String, String> {
        let len = self.read_u32()? as usize;
        let bytes = self.read_bytes(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|e| format!("Invalid SimCache UTF-8: {e}"))
    }

    /// Read a length-prefixed vector of `u32`.
    pub fn read_u32_vec(&mut self) -> Result<Vec<u32>, String> {
        let len = self.read_u32()? as usize;
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(self.read_u32()?);
        }
        Ok(out)
    }
}

/// Write a length-prefixed UTF-8 string into `out`.
fn write_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// Write a length-prefixed `u32` slice into `out`.
fn write_u32_vec(out: &mut Vec<u8>, values: &[u32]) {
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    for &v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Serialize one `FNiagaraSimCacheDataBuffersLayout` into `out`.
fn write_layout(out: &mut Vec<u8>, layout: &FNiagaraSimCacheDataBuffersLayout) {
    write_str(out, &layout.layout_name);
    out.push(u8::from(layout.b_local_space));
    out.push(u8::from(layout.b_allow_interpolation));
    out.extend_from_slice(&layout.float_count.to_le_bytes());
    out.extend_from_slice(&layout.half_count.to_le_bytes());
    out.extend_from_slice(&layout.int32_count.to_le_bytes());
    out.extend_from_slice(&(layout.variables.len() as u32).to_le_bytes());
    for var in &layout.variables {
        write_str(out, &var.variable.name);
        write_str(out, &var.variable.type_name);
        out.extend_from_slice(&var.float_offset.to_le_bytes());
        out.extend_from_slice(&var.float_count.to_le_bytes());
        out.extend_from_slice(&var.half_offset.to_le_bytes());
        out.extend_from_slice(&var.half_count.to_le_bytes());
        out.extend_from_slice(&var.int32_offset.to_le_bytes());
        out.extend_from_slice(&var.int32_count.to_le_bytes());
    }
    write_str_vec(out, &layout.rebase_variable_names);
    write_str_vec(out, &layout.interp_variable_names);
}

/// Deserialize one `FNiagaraSimCacheDataBuffersLayout` from `reader`.
fn read_layout(reader: &mut ByteReader<'_>) -> Result<FNiagaraSimCacheDataBuffersLayout, String> {
    let layout_name = reader.read_string()?;
    let flags = reader.read_bytes(2)?;
    let float_count = reader.read_u16()?;
    let half_count = reader.read_u16()?;
    let int32_count = reader.read_u16()?;
    let var_count = reader.read_u32()? as usize;
    let mut variables = Vec::with_capacity(var_count);
    for _ in 0..var_count {
        let name = reader.read_string()?;
        let type_name = reader.read_string()?;
        let float_offset = reader.read_u16()?;
        let float_count = reader.read_u16()?;
        let half_offset = reader.read_u16()?;
        let half_count = reader.read_u16()?;
        let int32_offset = reader.read_u16()?;
        let int32_count = reader.read_u16()?;
        variables.push(FNiagaraSimCacheVariable {
            variable: FNiagaraVariableBase {
                name,
                type_name,
                layout_info: FNiagaraTypeLayoutInfo {
                    float_components: u32::from(float_count),
                    int32_components: u32::from(int32_count),
                    half_components: u32::from(half_count),
                },
            },
            float_offset,
            float_count,
            half_offset,
            half_count,
            int32_offset,
            int32_count,
        });
    }
    let rebase_variable_names = read_str_vec(reader)?;
    let interp_variable_names = read_str_vec(reader)?;
    Ok(FNiagaraSimCacheDataBuffersLayout {
        layout_name,
        sim_target: ENiagaraSimTarget::CPUSim,
        variables,
        float_count,
        half_count,
        int32_count,
        b_local_space: flags[0] != 0,
        b_allow_interpolation: flags[1] != 0,
        b_allow_velocity_extrapolation: false,
        rebase_variable_names,
        interp_variable_names,
    })
}

/// Write a length-prefixed vector of strings into `out`.
fn write_str_vec(out: &mut Vec<u8>, values: &[String]) {
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    for s in values {
        write_str(out, s);
    }
}

/// Read a length-prefixed vector of strings from `reader`.
fn read_str_vec(reader: &mut ByteReader<'_>) -> Result<Vec<String>, String> {
    let len = reader.read_u32()? as usize;
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        out.push(reader.read_string()?);
    }
    Ok(out)
}
