/// Canonical VM/HLSL function names matching `NiagaraDataInterfaceVectorField.cpp`.
pub const FN_SAMPLE_VECTOR_FIELD: &str = "SampleVectorField";
pub const FN_LOAD_VECTOR_FIELD: &str = "LoadVectorField";
pub const FN_GET_FIELD_DIMENSIONS: &str = "GetFieldDimensions";
pub const FN_GET_FIELD_BOUNDS: &str = "GetFieldBounds";
pub const FN_GET_FIELD_TILING_AXES: &str = "GetFieldTilingAxes";

/// Static 3D volumetric vector field matching UE `UVectorFieldStatic`.
#[derive(Clone, Debug, PartialEq)]
pub struct FVectorFieldStatic {
    pub size_x: u32,
    pub size_y: u32,
    pub size_z: u32,
    pub intensity: f32,
    pub min_bounds: [f32; 3],
    pub max_bounds: [f32; 3],
    pub b_allow_cpu_access: bool,
    pub cpu_data: Vec<[f32; 3]>,
}

impl Default for FVectorFieldStatic {
    /// Construct a unit-cube static vector field with zeroed storage.
    fn default() -> Self {
        Self {
            size_x: 0,
            size_y: 0,
            size_z: 0,
            intensity: 1.0,
            min_bounds: [0.0; 3],
            max_bounds: [1.0; 3],
            b_allow_cpu_access: true,
            cpu_data: Vec::new(),
        }
    }
}

impl FVectorFieldStatic {
    /// Create a uniformly filled static vector field of dimensions `(sx, sy, sz)`.
    pub fn filled(
        dims: [u32; 3],
        min_bounds: [f32; 3],
        max_bounds: [f32; 3],
        intensity: f32,
        value: [f32; 3],
    ) -> Self {
        let count = (dims[0] as usize) * (dims[1] as usize) * (dims[2] as usize);
        Self {
            size_x: dims[0],
            size_y: dims[1],
            size_z: dims[2],
            intensity,
            min_bounds,
            max_bounds,
            b_allow_cpu_access: true,
            cpu_data: vec![value; count],
        }
    }

    /// Return true when non-empty CPU grid data matches declared dimensions.
    pub fn has_cpu_data(&self) -> bool {
        let expected = (self.size_x as usize)
            .saturating_mul(self.size_y as usize)
            .saturating_mul(self.size_z as usize);
        expected > 0 && self.cpu_data.len() == expected
    }

    /// Return the raw voxel vector at `(x, y, z)`, returning zero if out of range.
    pub fn load_voxel(&self, x: i32, y: i32, z: i32) -> [f32; 3] {
        if x < 0
            || y < 0
            || z < 0
            || x as u32 >= self.size_x
            || y as u32 >= self.size_y
            || z as u32 >= self.size_z
        {
            return [0.0; 3];
        }
        let idx = (x as usize)
            + (y as usize) * (self.size_x as usize)
            + (z as usize) * (self.size_x as usize) * (self.size_y as usize);
        self.cpu_data.get(idx).copied().unwrap_or([0.0; 3])
    }

    /// Evaluate trilinearly interpolated vector field sample in grid-cell coordinates.
    pub fn filtered_sample(&self, cell_pos: [f32; 3], tiling_axes: [bool; 3]) -> [f32; 3] {
        if !self.has_cpu_data() {
            return [0.0; 3];
        }
        let (x0, x1, fx) = axis_sample_coords(cell_pos[0], self.size_x as i32, tiling_axes[0]);
        let (y0, y1, fy) = axis_sample_coords(cell_pos[1], self.size_y as i32, tiling_axes[1]);
        let (z0, z1, fz) = axis_sample_coords(cell_pos[2], self.size_z as i32, tiling_axes[2]);

        let c000 = self.load_voxel(x0, y0, z0);
        let c100 = self.load_voxel(x1, y0, z0);
        let c010 = self.load_voxel(x0, y1, z0);
        let c110 = self.load_voxel(x1, y1, z0);
        let c001 = self.load_voxel(x0, y0, z1);
        let c101 = self.load_voxel(x1, y0, z1);
        let c011 = self.load_voxel(x0, y1, z1);
        let c111 = self.load_voxel(x1, y1, z1);

        let c00 = lerp3(c000, c100, fx);
        let c10 = lerp3(c010, c110, fx);
        let c01 = lerp3(c001, c101, fx);
        let c11 = lerp3(c011, c111, fx);
        let c0 = lerp3(c00, c10, fy);
        let c1 = lerp3(c01, c11, fy);
        lerp3(c0, c1, fz)
    }
}

/// Vector field Niagara data interface matching UE `UNiagaraDataInterfaceVectorField`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceVectorField {
    pub field: Option<FVectorFieldStatic>,
    pub b_tile_x: bool,
    pub b_tile_y: bool,
    pub b_tile_z: bool,
}

impl UNiagaraDataInterfaceVectorField {
    /// Return per-axis tiling flags encoded as `[0.0 | 1.0; 3]`.
    pub fn get_tiling_axes(&self) -> [f32; 3] {
        [
            if self.b_tile_x { 1.0 } else { 0.0 },
            if self.b_tile_y { 1.0 } else { 0.0 },
            if self.b_tile_z { 1.0 } else { 0.0 },
        ]
    }

    /// Return grid dimensions `(SizeX, SizeY, SizeZ)` or `[1, 1, 1]` when unbound.
    pub fn get_dimensions(&self) -> [f32; 3] {
        match self.field.as_ref() {
            Some(f) => [f.size_x as f32, f.size_y as f32, f.size_z as f32],
            None => [1.0, 1.0, 1.0],
        }
    }

    /// Return field minimum bounds or `[-1, -1, -1]` when unbound.
    pub fn get_min_bounds(&self) -> [f32; 3] {
        self.field
            .as_ref()
            .map_or([-1.0, -1.0, -1.0], |f| f.min_bounds)
    }

    /// Return field maximum bounds or `[1, 1, 1]` when unbound.
    pub fn get_max_bounds(&self) -> [f32; 3] {
        self.field
            .as_ref()
            .map_or([1.0, 1.0, 1.0], |f| f.max_bounds)
    }

    /// Compute the 3-bit sampler state index `tile_x + 2*tile_y + 4*tile_z`.
    pub fn sampler_state_index(&self) -> usize {
        usize::from(self.b_tile_x) + 2 * usize::from(self.b_tile_y) + 4 * usize::from(self.b_tile_z)
    }

    /// Sample the vector field at a local-space position using UE's half-cell-shifted trilinear lookup.
    pub fn sample_vector_field(&self, pos: [f32; 3]) -> [f32; 3] {
        let Some(field) = self.field.as_ref() else {
            return [0.0; 3];
        };
        if !field.b_allow_cpu_access || !field.has_cpu_data() {
            return [0.0; 3];
        }
        let bound_size = [
            field.max_bounds[0] - field.min_bounds[0],
            field.max_bounds[1] - field.min_bounds[1],
            field.max_bounds[2] - field.min_bounds[2],
        ];
        if bound_size[0].min(bound_size[1]).min(bound_size[2]) <= 1e-4 {
            return [0.0; 3];
        }
        let cell_pos = [
            ((pos[0] - field.min_bounds[0]) / bound_size[0]) * (field.size_x as f32) - 0.5,
            ((pos[1] - field.min_bounds[1]) / bound_size[1]) * (field.size_y as f32) - 0.5,
            ((pos[2] - field.min_bounds[2]) / bound_size[2]) * (field.size_z as f32) - 0.5,
        ];
        field.filtered_sample(cell_pos, [self.b_tile_x, self.b_tile_y, self.b_tile_z])
    }

    /// Batch-sample SoA coordinate slices into SoA output slices for auto-vectorization.
    pub fn sample_vector_field_batch(
        &self,
        in_x: &[f32],
        in_y: &[f32],
        in_z: &[f32],
        out_x: &mut [f32],
        out_y: &mut [f32],
        out_z: &mut [f32],
    ) {
        let count = in_x
            .len()
            .min(in_y.len())
            .min(in_z.len())
            .min(out_x.len())
            .min(out_y.len())
            .min(out_z.len());
        for i in 0..count {
            let v = self.sample_vector_field([in_x[i], in_y[i], in_z[i]]);
            out_x[i] = v[0];
            out_y[i] = v[1];
            out_z[i] = v[2];
        }
    }

    /// Load a discrete voxel from the vector field, returning `[0, 0, 0]` for out-of-bounds indices.
    pub fn load_vector_field(&self, index: [i32; 3]) -> [f32; 3] {
        let Some(field) = self.field.as_ref() else {
            return [0.0; 3];
        };
        if !field.b_allow_cpu_access || !field.has_cpu_data() {
            return [0.0; 3];
        }
        field.load_voxel(index[0], index[1], index[2])
    }
}

/// Compute lower/upper voxel indices and interpolation weight along one axis.
fn axis_sample_coords(coord: f32, size: i32, b_tile: bool) -> (i32, i32, f32) {
    if size <= 1 {
        return (0, 0, 0.0);
    }
    let f0 = coord.floor();
    let frac = coord - f0;
    let i0_raw = f0 as i32;
    let i1_raw = i0_raw + 1;
    if b_tile {
        (i0_raw.rem_euclid(size), i1_raw.rem_euclid(size), frac)
    } else {
        (
            i0_raw.clamp(0, size - 1),
            i1_raw.clamp(0, size - 1),
            frac.clamp(0.0, 1.0),
        )
    }
}

/// Linearly interpolate two 3D vectors.
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
