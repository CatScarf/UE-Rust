use crate::niagara_data_channel::ETickingGroup;

/// Source resolution order matching UE `ENDISocketReaderSourceMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDISocketReaderSourceMode {
    #[default]
    Default,
    ParameterBindingOnly,
    AttachedParentOnly,
    SourceOnly,
}

/// Socket transform sample with current and previous frame poses for velocity calculation.
#[derive(Clone, Debug, PartialEq)]
pub struct FSocketTransformEntry {
    pub socket_name: String,
    pub location: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub prev_location: [f32; 3],
    pub prev_rotation: [f32; 4],
    pub prev_scale: [f32; 3],
    pub b_filtered: bool,
}

impl FSocketTransformEntry {
    /// Create a stationary socket entry at `location` with identity rotation and unit scale.
    pub fn new(socket_name: impl Into<String>, location: [f32; 3]) -> Self {
        Self {
            socket_name: socket_name.into(),
            location,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            prev_location: location,
            prev_rotation: [0.0, 0.0, 0.0, 1.0],
            prev_scale: [1.0, 1.0, 1.0],
            b_filtered: false,
        }
    }
}

/// Per-instance socket table storing filtered sockets before unfiltered sockets matching UE 6.
#[derive(Clone, Debug, Default)]
pub struct FNDISocketReaderInstanceData {
    pub sockets: Vec<FSocketTransformEntry>,
    pub num_filtered_sockets: usize,
    pub num_unfiltered_sockets: usize,
    pub inv_delta_seconds: f32,
    pub b_is_data_valid: bool,
}

impl FNDISocketReaderInstanceData {
    /// Return total socket count (filtered + unfiltered).
    pub fn num_sockets(&self) -> usize {
        self.sockets.len()
    }

    /// Look up socket index by name.
    pub fn find_socket_index(&self, name: &str) -> Option<usize> {
        self.sockets.iter().position(|s| s.socket_name == name)
    }

    /// Return current-frame `(location, rotation, scale)` for `socket_index`.
    pub fn get_socket_transform(
        &self,
        socket_index: usize,
    ) -> Option<([f32; 3], [f32; 4], [f32; 3])> {
        let s = self.sockets.get(socket_index)?;
        Some((s.location, s.rotation, s.scale))
    }

    /// Return linearly interpolated socket position between previous and current frame at `interp`.
    pub fn get_socket_position_interpolated(
        &self,
        socket_index: usize,
        interp: f32,
    ) -> Option<[f32; 3]> {
        let s = self.sockets.get(socket_index)?;
        let t = interp.clamp(0.0, 1.0);
        Some([
            s.prev_location[0] + (s.location[0] - s.prev_location[0]) * t,
            s.prev_location[1] + (s.location[1] - s.prev_location[1]) * t,
            s.prev_location[2] + (s.location[2] - s.prev_location[2]) * t,
        ])
    }

    /// Return socket linear velocity `(current - previous) * inv_delta_seconds`.
    pub fn get_socket_velocity(&self, socket_index: usize) -> Option<[f32; 3]> {
        let s = self.sockets.get(socket_index)?;
        Some([
            (s.location[0] - s.prev_location[0]) * self.inv_delta_seconds,
            (s.location[1] - s.prev_location[1]) * self.inv_delta_seconds,
            (s.location[2] - s.prev_location[2]) * self.inv_delta_seconds,
        ])
    }
}

/// Niagara Data Interface reading mesh/component socket transforms (`UNiagaraDataInterfaceSocketReader`).
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceSocketReader {
    pub source_mode: ENDISocketReaderSourceMode,
    pub filtered_sockets: Vec<String>,
    pub attach_component_tag: String,
    pub object_parameter_binding: String,
    pub b_update_sockets_per_frame: bool,
    pub b_require_current_frame_data: bool,
}

impl Default for UNiagaraDataInterfaceSocketReader {
    /// Construct a SocketReader DI matching UE 6 defaults.
    fn default() -> Self {
        Self {
            source_mode: ENDISocketReaderSourceMode::Default,
            filtered_sockets: Vec::new(),
            attach_component_tag: String::new(),
            object_parameter_binding: String::new(),
            b_update_sockets_per_frame: true,
            b_require_current_frame_data: true,
        }
    }
}

impl UNiagaraDataInterfaceSocketReader {
    /// Calculate required tick group (`PostPhysics` when current-frame skeletal data is required).
    pub fn calculate_tick_group(&self) -> ETickingGroup {
        if self.b_require_current_frame_data {
            ETickingGroup::PostPhysics
        } else {
            ETickingGroup::PrePhysics
        }
    }

    /// Partition `source_sockets` into filtered-first followed by unfiltered, updating previous poses.
    pub fn update_sockets(
        &self,
        inst: &mut FNDISocketReaderInstanceData,
        source_sockets: &[FSocketTransformEntry],
        delta_seconds: f32,
    ) {
        if !self.b_update_sockets_per_frame && inst.b_is_data_valid {
            return;
        }
        let mut filtered = Vec::new();
        let mut unfiltered = Vec::new();
        for src in source_sockets {
            let mut entry = src.clone();
            if let Some(prev_idx) = inst.find_socket_index(&src.socket_name) {
                let prev = &inst.sockets[prev_idx];
                entry.prev_location = prev.location;
                entry.prev_rotation = prev.rotation;
                entry.prev_scale = prev.scale;
            }
            if self.filtered_sockets.contains(&entry.socket_name) {
                entry.b_filtered = true;
                filtered.push(entry);
            } else {
                entry.b_filtered = false;
                unfiltered.push(entry);
            }
        }
        inst.num_filtered_sockets = filtered.len();
        inst.num_unfiltered_sockets = unfiltered.len();
        inst.sockets.clear();
        inst.sockets.extend(filtered);
        inst.sockets.extend(unfiltered);
        inst.inv_delta_seconds = if delta_seconds > 1e-6 {
            1.0 / delta_seconds
        } else {
            0.0
        };
        inst.b_is_data_valid = !inst.sockets.is_empty();
    }
}
