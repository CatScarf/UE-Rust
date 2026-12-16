use crate::niagara_data_interface_rw::INDEX_NONE_U32;

/// Coordinate space used when exporting mesh batches (`ENiagaraRendererReadbackCoordinateSpace`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraRendererReadbackCoordinateSpace {
    #[default]
    World,
    Local,
}

/// Vertex attributes selectable for custom texture-coordinate packing (`ENiagaraRendererReadbackAttribute`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ENiagaraRendererReadbackAttribute {
    DynamicParameter0X = 0,
    DynamicParameter0Y = 1,
    DynamicParameter0Z = 2,
    DynamicParameter0W = 3,
    DynamicParameter1X = 4,
    DynamicParameter1Y = 5,
    DynamicParameter1Z = 6,
    DynamicParameter1W = 7,
    DynamicParameter2X = 8,
    DynamicParameter2Y = 9,
    DynamicParameter2Z = 10,
    DynamicParameter2W = 11,
    DynamicParameter3X = 12,
    DynamicParameter3Y = 13,
    DynamicParameter3Z = 14,
    DynamicParameter3W = 15,
    TexCoord0U = 16,
    TexCoord0V = 17,
    TexCoord1U = 18,
    TexCoord1V = 19,
    TexCoord2U = 20,
    TexCoord2V = 21,
    TexCoord3U = 22,
    TexCoord3V = 23,
    TexCoord4U = 24,
    TexCoord4V = 25,
    TexCoord5U = 26,
    TexCoord5V = 27,
    TexCoord6U = 28,
    TexCoord6V = 29,
    TexCoord7U = 30,
    TexCoord7V = 31,
}

/// Configuration for capturing Niagara renderer geometry (`FNiagaraRendererReadbackParameters`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraRendererReadbackParameters {
    pub coordinate_space: ENiagaraRendererReadbackCoordinateSpace,
    pub b_export_position: bool,
    pub b_export_tangent_basis: bool,
    pub b_export_color: bool,
    pub export_num_tex_coords: u32,
    pub export_tex_coord_bindings: Vec<ENiagaraRendererReadbackAttribute>,
    pub b_export_materials: bool,
    pub b_apply_wpo: bool,
    pub view_index_to_capture: Option<i32>,
}

impl Default for FNiagaraRendererReadbackParameters {
    /// Construct default world-space geometry readback parameters matching UE defaults.
    fn default() -> Self {
        Self {
            coordinate_space: ENiagaraRendererReadbackCoordinateSpace::World,
            b_export_position: true,
            b_export_tangent_basis: true,
            b_export_color: true,
            export_num_tex_coords: 1,
            export_tex_coord_bindings: Vec::new(),
            b_export_materials: true,
            b_apply_wpo: false,
            view_index_to_capture: Some(0),
        }
    }
}

/// Material section range within a captured geometry buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraRendererReadbackSection {
    pub material_id: Option<u64>,
    pub first_triangle: u32,
    pub num_triangles: u32,
}

/// Unpacked vertex record supplied when appending vertices to a readback capture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraReadbackVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub tangent_x: [f32; 3],
    pub tangent_y: [f32; 3],
    pub tangent_z: [f32; 3],
    pub tex_coords: Vec<[f32; 2]>,
}

/// Packed vertex buffer and section table matching UE `FNiagaraRendererReadbackResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraRendererReadbackResult {
    pub num_vertices: u32,
    pub vertex_stride: u32,
    pub vertex_position_offset: u32,
    pub vertex_color_offset: u32,
    pub vertex_tangent_basis_offset: u32,
    pub vertex_tex_coord_offset: u32,
    pub vertex_tex_coord_num: u32,
    pub vertex_tex_coord_bindings: [u32; 16],
    pub vertex_data: Vec<u8>,
    pub sections: Vec<FNiagaraRendererReadbackSection>,
    pub errors: Vec<String>,
}

impl Default for FNiagaraRendererReadbackResult {
    /// Construct an empty readback result with default TexCoord0..7 attribute bindings.
    fn default() -> Self {
        let mut bindings = [0u32; 16];
        for (i, slot) in bindings.iter_mut().enumerate() {
            *slot = (ENiagaraRendererReadbackAttribute::TexCoord0U as u32) + (i as u32);
        }
        Self {
            num_vertices: 0,
            vertex_stride: 0,
            vertex_position_offset: INDEX_NONE_U32,
            vertex_color_offset: INDEX_NONE_U32,
            vertex_tangent_basis_offset: INDEX_NONE_U32,
            vertex_tex_coord_offset: INDEX_NONE_U32,
            vertex_tex_coord_num: 0,
            vertex_tex_coord_bindings: bindings,
            vertex_data: Vec::new(),
            sections: Vec::new(),
            errors: Vec::new(),
        }
    }
}

impl FNiagaraRendererReadbackResult {
    /// Configure interleaved byte layout from `params` matching UE vertex export stride.
    pub fn from_parameters(params: &FNiagaraRendererReadbackParameters) -> Self {
        let mut res = Self::default();
        let mut offset = 0u32;
        if params.b_export_position {
            res.vertex_position_offset = offset;
            offset += 12;
        }
        if params.b_export_color {
            res.vertex_color_offset = offset;
            offset += 16;
        }
        if params.b_export_tangent_basis {
            res.vertex_tangent_basis_offset = offset;
            offset += 36;
        }
        let tc_num = params.export_num_tex_coords.min(8);
        if tc_num > 0 {
            res.vertex_tex_coord_offset = offset;
            res.vertex_tex_coord_num = tc_num;
            offset += tc_num * 8;
        }
        for (i, &attr) in params.export_tex_coord_bindings.iter().take(16).enumerate() {
            res.vertex_tex_coord_bindings[i] = attr as u32;
        }
        res.vertex_stride = offset;
        res
    }

    /// Return true when positions were exported.
    pub fn has_position(&self) -> bool {
        self.vertex_position_offset != INDEX_NONE_U32
    }

    /// Return true when colors were exported.
    pub fn has_color(&self) -> bool {
        self.vertex_color_offset != INDEX_NONE_U32
    }

    /// Return true when tangent basis vectors were exported.
    pub fn has_tangent_basis(&self) -> bool {
        self.vertex_tangent_basis_offset != INDEX_NONE_U32
    }

    /// Return true when at least one texture coordinate set was exported.
    pub fn has_tex_coords(&self) -> bool {
        self.vertex_tex_coord_offset != INDEX_NONE_U32
    }

    /// Pack and append one vertex according to the configured interleaved layout.
    pub fn append_vertex(&mut self, v: &FNiagaraReadbackVertex) {
        let base = self.vertex_data.len();
        self.vertex_data
            .resize(base + self.vertex_stride as usize, 0);
        if self.has_position() {
            write_f32s(
                &mut self.vertex_data,
                base + self.vertex_position_offset as usize,
                &v.position,
            );
        }
        if self.has_color() {
            write_f32s(
                &mut self.vertex_data,
                base + self.vertex_color_offset as usize,
                &v.color,
            );
        }
        if self.has_tangent_basis() {
            let t_off = base + self.vertex_tangent_basis_offset as usize;
            write_f32s(&mut self.vertex_data, t_off, &v.tangent_x);
            write_f32s(&mut self.vertex_data, t_off + 12, &v.tangent_y);
            write_f32s(&mut self.vertex_data, t_off + 24, &v.tangent_z);
        }
        if self.has_tex_coords() {
            let tc_base = base + self.vertex_tex_coord_offset as usize;
            for i in 0..self.vertex_tex_coord_num as usize {
                let uv = v.tex_coords.get(i).copied().unwrap_or([0.0, 0.0]);
                write_f32s(&mut self.vertex_data, tc_base + i * 8, &uv);
            }
        }
        self.num_vertices += 1;
    }

    /// Decode exported position for `vertex`, defaulting to origin when unavailable.
    pub fn get_position(&self, vertex: u32) -> [f32; 3] {
        if !self.has_position() || vertex >= self.num_vertices {
            return [0.0; 3];
        }
        let off = (vertex * self.vertex_stride + self.vertex_position_offset) as usize;
        read_f32_3(&self.vertex_data, off)
    }

    /// Decode exported linear RGBA color for `vertex`, defaulting to white when unavailable.
    pub fn get_color(&self, vertex: u32) -> [f32; 4] {
        if !self.has_color() || vertex >= self.num_vertices {
            return [1.0; 4];
        }
        let off = (vertex * self.vertex_stride + self.vertex_color_offset) as usize;
        read_f32_4(&self.vertex_data, off)
    }

    /// Decode exported tangent X vector for `vertex`.
    pub fn get_tangent_x(&self, vertex: u32) -> [f32; 3] {
        self.read_tangent_slot(vertex, 0, [1.0, 0.0, 0.0])
    }

    /// Decode exported tangent Y vector for `vertex`.
    pub fn get_tangent_y(&self, vertex: u32) -> [f32; 3] {
        self.read_tangent_slot(vertex, 12, [0.0, 1.0, 0.0])
    }

    /// Decode exported tangent Z (normal) vector for `vertex`.
    pub fn get_tangent_z(&self, vertex: u32) -> [f32; 3] {
        self.read_tangent_slot(vertex, 24, [0.0, 0.0, 1.0])
    }

    /// Decode one 3-float vector from the tangent basis block.
    fn read_tangent_slot(&self, vertex: u32, delta: u32, fallback: [f32; 3]) -> [f32; 3] {
        if !self.has_tangent_basis() || vertex >= self.num_vertices {
            return fallback;
        }
        let off = (vertex * self.vertex_stride + self.vertex_tangent_basis_offset + delta) as usize;
        read_f32_3(&self.vertex_data, off)
    }

    /// Decode exported texture coordinate `tex_coord_index` for `vertex`.
    pub fn get_tex_coord(&self, vertex: u32, tex_coord_index: u32) -> [f32; 2] {
        if !self.has_tex_coords()
            || vertex >= self.num_vertices
            || tex_coord_index >= self.vertex_tex_coord_num
        {
            return [0.0, 0.0];
        }
        let off = (vertex * self.vertex_stride + self.vertex_tex_coord_offset + tex_coord_index * 8)
            as usize;
        [
            read_f32(&self.vertex_data, off),
            read_f32(&self.vertex_data, off + 4),
        ]
    }
}

/// Frame-level capture manager coordinating Niagara renderer geometry readback.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraRendererReadbackCapture {
    capturing_depth: u32,
    pending_parameters: Option<FNiagaraRendererReadbackParameters>,
    active_result: Option<FNiagaraRendererReadbackResult>,
}

impl FNiagaraRendererReadbackCapture {
    /// Queue a capture request for the next rendered frame.
    pub fn enqueue_readback(&mut self, params: FNiagaraRendererReadbackParameters) {
        self.active_result = Some(FNiagaraRendererReadbackResult::from_parameters(&params));
        self.pending_parameters = Some(params);
    }

    /// Enter a mesh-batch capture scope (`NiagaraRendererReadback::BeginCapture`).
    pub fn begin_capture(&mut self) {
        self.capturing_depth += 1;
    }

    /// Leave a mesh-batch capture scope (`NiagaraRendererReadback::EndCapture`).
    pub fn end_capture(&mut self) {
        self.capturing_depth = self.capturing_depth.saturating_sub(1);
    }

    /// Return true while inside an active capture scope.
    pub fn is_capturing(&self) -> bool {
        self.capturing_depth > 0
    }

    /// Capture one triangle mesh batch if its view index matches the requested view filter.
    pub fn capture_mesh_batch(
        &mut self,
        view_index: i32,
        material_id: Option<u64>,
        vertices: &[FNiagaraReadbackVertex],
    ) -> bool {
        if !self.is_capturing() {
            return false;
        }
        let Some(params) = self.pending_parameters.as_ref() else {
            return false;
        };
        if let Some(req_view) = params.view_index_to_capture
            && req_view != view_index
        {
            return false;
        }
        let Some(res) = self.active_result.as_mut() else {
            return false;
        };
        let first_triangle = res.num_vertices / 3;
        for v in vertices {
            res.append_vertex(v);
        }
        let num_triangles = (vertices.len() as u32) / 3;
        if num_triangles > 0 {
            res.sections.push(FNiagaraRendererReadbackSection {
                material_id: if params.b_export_materials {
                    material_id
                } else {
                    None
                },
                first_triangle,
                num_triangles,
            });
        }
        true
    }

    /// Finalize and return the captured readback result for the completed frame.
    pub fn complete_frame(&mut self) -> Option<FNiagaraRendererReadbackResult> {
        self.pending_parameters = None;
        self.active_result.take()
    }
}

/// Write a slice of `f32` values in little-endian byte order into `dst` at `offset`.
fn write_f32s(dst: &mut [u8], offset: usize, vals: &[f32]) {
    for (i, &v) in vals.iter().enumerate() {
        let start = offset + i * 4;
        if let Some(slot) = dst.get_mut(start..start + 4) {
            slot.copy_from_slice(&v.to_le_bytes());
        }
    }
}

/// Read one little-endian `f32` from `src` at `offset`.
fn read_f32(src: &[u8], offset: usize) -> f32 {
    src.get(offset..offset + 4)
        .and_then(|b| b.try_into().ok())
        .map_or(0.0, f32::from_le_bytes)
}

/// Read three little-endian `f32` values from `src` at `offset`.
fn read_f32_3(src: &[u8], offset: usize) -> [f32; 3] {
    [
        read_f32(src, offset),
        read_f32(src, offset + 4),
        read_f32(src, offset + 8),
    ]
}

/// Read four little-endian `f32` values from `src` at `offset`.
fn read_f32_4(src: &[u8], offset: usize) -> [f32; 4] {
    [
        read_f32(src, offset),
        read_f32(src, offset + 4),
        read_f32(src, offset + 8),
        read_f32(src, offset + 12),
    ]
}
