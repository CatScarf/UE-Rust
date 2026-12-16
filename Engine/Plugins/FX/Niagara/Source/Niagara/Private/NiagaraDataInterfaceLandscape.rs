/// Landscape actor resolution mode matching UE `ENDILandscape_SourceMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDILandscapeSourceMode {
    #[default]
    Default,
    Source,
    AttachParent,
}

/// CPU-sampled 2D terrain heightfield & physical material grid backing `UNiagaraDataInterfaceLandscape`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDILandscapeHeightField {
    pub width: usize,
    pub height: usize,
    pub origin_xy: [f64; 2],
    pub quad_size_xy: [f64; 2],
    pub heights: Vec<f32>,
    pub physical_material_indices: Vec<i32>,
}

impl FNDILandscapeHeightField {
    /// Construct a heightfield grid with `width * height` vertices and world quad spacing.
    pub fn new(
        width: usize,
        height: usize,
        origin_xy: [f64; 2],
        quad_size_xy: [f64; 2],
        heights: Vec<f32>,
    ) -> Self {
        let count = width.saturating_mul(height);
        let mut h = heights;
        h.resize(count, 0.0);
        Self {
            width,
            height,
            origin_xy,
            quad_size_xy: [quad_size_xy[0].max(1e-4), quad_size_xy[1].max(1e-4)],
            heights: h,
            physical_material_indices: vec![-1; count],
        }
    }

    /// Convert world `(x, y)` coordinates into continuous grid cell coordinates `(gx, gy)`.
    fn world_to_grid(&self, world_x: f64, world_y: f64) -> Option<(f64, f64)> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let gx = (world_x - self.origin_xy[0]) / self.quad_size_xy[0];
        let gy = (world_y - self.origin_xy[1]) / self.quad_size_xy[1];
        if gx < 0.0 || gy < 0.0 || gx > (self.width - 1) as f64 || gy > (self.height - 1) as f64 {
            return None;
        }
        Some((gx, gy))
    }

    /// Read height at clamped integer vertex coordinates `(ix, iy)`.
    fn sample_vertex(&self, ix: usize, iy: usize) -> f32 {
        let cx = ix.min(self.width.saturating_sub(1));
        let cy = iy.min(self.height.saturating_sub(1));
        self.heights
            .get(cy * self.width + cx)
            .copied()
            .unwrap_or(0.0)
    }

    /// Bilinearly sample landscape elevation at world `(x, y)`, returning `(b_valid, height)`.
    pub fn get_height(&self, world_x: f64, world_y: f64) -> (bool, f32) {
        let Some((gx, gy)) = self.world_to_grid(world_x, world_y) else {
            return (false, 0.0);
        };
        let x0 = gx.floor() as usize;
        let y0 = gy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = (gx - x0 as f64) as f32;
        let ty = (gy - y0 as f64) as f32;

        let h00 = self.sample_vertex(x0, y0);
        let h10 = self.sample_vertex(x1, y0);
        let h01 = self.sample_vertex(x0, y1);
        let h11 = self.sample_vertex(x1, y1);
        let hx0 = h00 + (h10 - h00) * tx;
        let hx1 = h01 + (h11 - h01) * tx;
        (true, hx0 + (hx1 - hx0) * ty)
    }

    /// Compute unit surface normal at world `(x, y)` via central finite differences.
    pub fn get_world_normal(&self, world_x: f64, world_y: f64) -> (bool, [f32; 3]) {
        let Some((gx, gy)) = self.world_to_grid(world_x, world_y) else {
            return (false, [0.0, 0.0, 1.0]);
        };
        let ix = gx.round() as usize;
        let iy = gy.round() as usize;
        let x_prev = ix.saturating_sub(1);
        let x_next = (ix + 1).min(self.width - 1);
        let y_prev = iy.saturating_sub(1);
        let y_next = (iy + 1).min(self.height - 1);

        let dx = ((x_next - x_prev).max(1) as f64 * self.quad_size_xy[0]) as f32;
        let dy = ((y_next - y_prev).max(1) as f64 * self.quad_size_xy[1]) as f32;
        let dz_dx = (self.sample_vertex(x_next, iy) - self.sample_vertex(x_prev, iy)) / dx;
        let dz_dy = (self.sample_vertex(ix, y_next) - self.sample_vertex(ix, y_prev)) / dy;

        let nx = -dz_dx;
        let ny = -dz_dy;
        let nz = 1.0f32;
        let inv_len = (nx * nx + ny * ny + nz * nz).sqrt().recip();
        (true, [nx * inv_len, ny * inv_len, nz * inv_len])
    }

    /// Return the nearest physical material index at world `(x, y)`.
    pub fn get_physical_material_index(&self, world_x: f64, world_y: f64) -> (bool, i32) {
        let Some((gx, gy)) = self.world_to_grid(world_x, world_y) else {
            return (false, -1);
        };
        let ix = (gx.round() as usize).min(self.width - 1);
        let iy = (gy.round() as usize).min(self.height - 1);
        let idx = self
            .physical_material_indices
            .get(iy * self.width + ix)
            .copied()
            .unwrap_or(-1);
        (idx >= 0, idx)
    }
}

/// Niagara Data Interface sampling landscape height, normal, and physical materials.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceLandscape {
    pub source_mode: ENDILandscapeSourceMode,
    pub physical_material_names: Vec<String>,
    pub b_virtual_textures_supported: bool,
    pub height_field: Option<FNDILandscapeHeightField>,
}

impl Default for UNiagaraDataInterfaceLandscape {
    /// Construct a Landscape DI matching UE 6 property defaults.
    fn default() -> Self {
        Self {
            source_mode: ENDILandscapeSourceMode::Default,
            physical_material_names: Vec::new(),
            b_virtual_textures_supported: true,
            height_field: None,
        }
    }
}

impl UNiagaraDataInterfaceLandscape {
    /// Construct a Landscape DI backed by `height_field`.
    pub fn new(height_field: FNDILandscapeHeightField) -> Self {
        Self {
            height_field: Some(height_field),
            ..Default::default()
        }
    }

    /// Sample height at world `(x, y)`.
    pub fn get_height(&self, world_x: f64, world_y: f64) -> (bool, f32) {
        self.height_field
            .as_ref()
            .map_or((false, 0.0), |hf| hf.get_height(world_x, world_y))
    }

    /// Sample world surface normal at world `(x, y)`.
    pub fn get_world_normal(&self, world_x: f64, world_y: f64) -> (bool, [f32; 3]) {
        self.height_field
            .as_ref()
            .map_or((false, [0.0, 0.0, 1.0]), |hf| {
                hf.get_world_normal(world_x, world_y)
            })
    }

    /// Sample physical material index at world `(x, y)`.
    pub fn get_physical_material_index(&self, world_x: f64, world_y: f64) -> (bool, i32) {
        self.height_field.as_ref().map_or((false, -1), |hf| {
            hf.get_physical_material_index(world_x, world_y)
        })
    }
}
