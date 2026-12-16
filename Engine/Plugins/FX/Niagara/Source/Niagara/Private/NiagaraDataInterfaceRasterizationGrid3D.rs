/// Per-instance fixed-point atomic rasterization 3D grid matching `RasterizationGrid3DRWInstanceData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FRasterizationGrid3DRWInstanceData {
    pub b_clear_before_non_iteration_stage: bool,
    pub total_num_attributes: i32,
    pub num_cells: [i32; 3],
    pub precision: f32,
    pub reset_value: i32,
    pub b_needs_realloc: bool,
    cells: Vec<i32>,
}

impl Default for FRasterizationGrid3DRWInstanceData {
    /// Construct an empty rasterization grid instance.
    fn default() -> Self {
        Self {
            b_clear_before_non_iteration_stage: true,
            total_num_attributes: 0,
            num_cells: [0, 0, 0],
            precision: 0.01,
            reset_value: 0,
            b_needs_realloc: false,
            cells: Vec::new(),
        }
    }
}

impl FRasterizationGrid3DRWInstanceData {
    /// Reallocate cell storage for `num_cells * total_num_attributes` and clear to `reset_value`.
    pub fn resize_buffers(&mut self) {
        let count = (self.num_cells[0].max(0) as usize)
            .saturating_mul(self.num_cells[1].max(0) as usize)
            .saturating_mul(self.num_cells[2].max(0) as usize)
            .saturating_mul(self.total_num_attributes.max(0) as usize);
        self.cells = vec![self.reset_value; count];
        self.b_needs_realloc = false;
    }

    /// Clear all rasterized cells back to `reset_value`.
    pub fn reset_grid(&mut self) {
        self.cells.fill(self.reset_value);
    }

    /// Quantize a floating-point value using `precision` matching UE fixed-point rasterization.
    pub fn quantize(&self, value: f32) -> i32 {
        let p = self.precision.max(1e-6);
        (value / p).round() as i32
    }

    /// Dequantize an integer cell value back to float.
    pub fn dequantize(&self, raw: i32) -> f32 {
        (raw as f32) * self.precision.max(1e-6)
    }

    /// Compute linear cell index for `(x, y, z, attribute)`.
    fn cell_index(&self, x: i32, y: i32, z: i32, attr: i32) -> Option<usize> {
        if x < 0
            || y < 0
            || z < 0
            || attr < 0
            || x >= self.num_cells[0]
            || y >= self.num_cells[1]
            || z >= self.num_cells[2]
            || attr >= self.total_num_attributes
        {
            return None;
        }
        let sx = self.num_cells[0] as usize;
        let sy = self.num_cells[1] as usize;
        let sz = self.num_cells[2] as usize;
        let plane = (attr as usize) * sx * sy * sz;
        Some(plane + (z as usize) * sx * sy + (y as usize) * sx + (x as usize))
    }

    /// Atomically add a quantized float value to cell `(x, y, z, attr)`.
    pub fn interlocked_add_float(&mut self, x: i32, y: i32, z: i32, attr: i32, value: f32) -> bool {
        let Some(idx) = self.cell_index(x, y, z, attr) else {
            return false;
        };
        let q = self.quantize(value);
        self.cells[idx] = self.cells[idx].saturating_add(q);
        true
    }

    /// Atomically store the maximum quantized float at cell `(x, y, z, attr)`.
    pub fn interlocked_max_float(&mut self, x: i32, y: i32, z: i32, attr: i32, value: f32) -> bool {
        let Some(idx) = self.cell_index(x, y, z, attr) else {
            return false;
        };
        let q = self.quantize(value);
        self.cells[idx] = self.cells[idx].max(q);
        true
    }

    /// Atomically store the minimum quantized float at cell `(x, y, z, attr)`.
    pub fn interlocked_min_float(&mut self, x: i32, y: i32, z: i32, attr: i32, value: f32) -> bool {
        let Some(idx) = self.cell_index(x, y, z, attr) else {
            return false;
        };
        let q = self.quantize(value);
        self.cells[idx] = self.cells[idx].min(q);
        true
    }

    /// Read dequantized float value from cell `(x, y, z, attr)`.
    pub fn get_float_value(&self, x: i32, y: i32, z: i32, attr: i32) -> f32 {
        let Some(idx) = self.cell_index(x, y, z, attr) else {
            return 0.0;
        };
        self.dequantize(self.cells[idx])
    }

    /// Update reset value from a float using current quantization precision.
    pub fn set_float_reset_value(&mut self, value: f32) {
        self.reset_value = self.quantize(value);
    }
}

/// Niagara Data Interface for atomic fixed-point 3D rasterization grids (`UNiagaraDataInterfaceRasterizationGrid3D`).
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceRasterizationGrid3D {
    pub num_cells: [i32; 3],
    pub num_attributes: i32,
    pub precision: f32,
    pub reset_value: i32,
}

impl Default for UNiagaraDataInterfaceRasterizationGrid3D {
    /// Construct a RasterizationGrid3D DI with UE 6 defaults.
    fn default() -> Self {
        Self {
            num_cells: [8, 8, 8],
            num_attributes: 1,
            precision: 0.01,
            reset_value: 0,
        }
    }
}

impl UNiagaraDataInterfaceRasterizationGrid3D {
    /// Construct a RasterizationGrid3D DI with explicit dimensions, attributes, and precision.
    pub fn new(num_cells: [i32; 3], num_attributes: i32, precision: f32) -> Self {
        Self {
            num_cells,
            num_attributes: num_attributes.max(1),
            precision: precision.max(1e-6),
            reset_value: 0,
        }
    }

    /// Allocate per-instance rasterization grid state.
    pub fn init_per_instance_data(&self) -> FRasterizationGrid3DRWInstanceData {
        let mut inst = FRasterizationGrid3DRWInstanceData {
            total_num_attributes: self.num_attributes,
            num_cells: self.num_cells,
            precision: self.precision,
            reset_value: self.reset_value,
            ..Default::default()
        };
        inst.resize_buffers();
        inst
    }
}
