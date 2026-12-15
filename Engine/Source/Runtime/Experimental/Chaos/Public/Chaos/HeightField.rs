use ue_core::transform::FVector;

use crate::bounding_volume::FAABB3;

/// Regular grid height field implicit shape.
#[derive(Clone, Debug)]
pub struct FHeightField {
    heights: Vec<f64>,
    material_indices: Vec<u8>,
    num_rows: usize,
    num_cols: usize,
    scale: FVector,
    max_height: f64,
}

impl FHeightField {
    /// Construct a height field from row-major heights and a positive grid scale.
    pub fn new(
        heights: Vec<f64>,
        material_indices: Vec<u8>,
        num_rows: usize,
        num_cols: usize,
        scale: FVector,
    ) -> Result<Self, String> {
        if num_rows < 2 || num_cols < 2 {
            return Err("Height field requires at least a two by two grid".into());
        }
        if heights.len() != num_rows * num_cols {
            return Err("Height field height count does not match the grid".into());
        }
        if !scale.iter().all(|value| value.is_finite() && *value > 0.) {
            return Err(format!("Invalid height field scale {scale:?}"));
        }
        if heights.iter().any(|value| !value.is_finite()) {
            return Err("Height field contains non-finite heights".into());
        }
        let max_height = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if material_indices.len() != heights.len() {
            return Err("Height field material count does not match the grid".into());
        }
        Ok(Self {
            heights,
            material_indices,
            num_rows,
            num_cols,
            scale,
            max_height,
        })
    }

    /// Return the stored height at a linear vertex index.
    pub fn get_height(&self, index: usize) -> Result<f64, String> {
        self.heights
            .get(index)
            .copied()
            .ok_or_else(|| format!("Height field vertex {index} does not exist"))
    }

    /// Return the stored height at a row and column vertex.
    pub fn get_height_at(&self, x: i32, y: i32) -> Result<f64, String> {
        if x < 0 || y < 0 || x as usize >= self.num_cols || y as usize >= self.num_rows {
            return Err(format!(
                "Height field grid location ({x}, {y}) is out of range"
            ));
        }
        Ok(self.heights[y as usize * self.num_cols + x as usize])
    }

    /// Sample the height field using bilinear interpolation at a local grid location.
    pub fn get_height_at_local(&self, location: [f64; 2]) -> Result<f64, String> {
        if !location.iter().all(|value| value.is_finite()) {
            return Err("Height field sample location must be finite".into());
        }
        let x = location[0].clamp(0., (self.num_cols - 1) as f64);
        let y = location[1].clamp(0., (self.num_rows - 1) as f64);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(self.num_cols - 1);
        let y1 = (y0 + 1).min(self.num_rows - 1);
        let tx = x - x0 as f64;
        let ty = y - y0 as f64;
        let h00 = self.heights[y0 * self.num_cols + x0];
        let h10 = self.heights[y0 * self.num_cols + x1];
        let h01 = self.heights[y1 * self.num_cols + x0];
        let h11 = self.heights[y1 * self.num_cols + x1];
        let bottom = h00 + (h10 - h00) * tx;
        let top = h01 + (h11 - h01) * tx;
        Ok(bottom + (top - bottom) * ty)
    }

    /// Return the number of grid rows.
    pub fn get_num_rows(&self) -> usize {
        self.num_rows
    }

    /// Return the number of grid columns.
    pub fn get_num_cols(&self) -> usize {
        self.num_cols
    }

    /// Return the grid scale.
    pub fn get_scale(&self) -> FVector {
        self.scale
    }

    /// Borrow the material index array.
    pub fn get_material_indices(&self) -> &[u8] {
        &self.material_indices
    }

    /// Return the world-space bounding box of the height field.
    pub fn get_bounding_box(&self) -> FAABB3 {
        FAABB3::new(
            [0., 0., 0.],
            [
                (self.num_cols - 1) as f64 * self.scale[0],
                (self.num_rows - 1) as f64 * self.scale[1],
                self.max_height * self.scale[2],
            ],
        )
    }

    /// Return the signed local height difference at a world point.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        let local: FVector = std::array::from_fn(|axis| point[axis] / self.scale[axis]);
        match self.get_height_at_local([local[0], local[1]]) {
            Ok(height) => (local[2] - height) * self.scale[2],
            Err(_) => point[2],
        }
    }

    /// Intersect a ray with the height field using marching and bisection.
    pub fn raycast(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
        thickness: f64,
    ) -> Result<Option<(f64, FVector, FVector, i32)>, String> {
        let direction_length = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !direction_length.is_finite()
            || direction_length <= 1e-12
            || !length.is_finite()
            || length <= 0.
            || !thickness.is_finite()
            || thickness < 0.
        {
            return Err("Invalid height field raycast arguments".into());
        }
        let unit_direction = direction.map(|value| value / direction_length);
        let steps = 128usize;
        let mut previous_t = 0.;
        let mut previous_signed = f64::INFINITY;
        for step in 0..=steps {
            let t = length * step as f64 / steps as f64;
            let point: FVector = std::array::from_fn(|axis| start[axis] + unit_direction[axis] * t);
            let signed = self.signed_distance(point) - thickness;
            if step > 0 && signed <= 0. && previous_signed > 0. {
                let mut low = previous_t;
                let mut high = t;
                for _ in 0..24 {
                    let middle = (low + high) * 0.5;
                    let middle_point: FVector =
                        std::array::from_fn(|axis| start[axis] + unit_direction[axis] * middle);
                    if self.signed_distance(middle_point) - thickness > 0. {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                let time = (low + high) * 0.5;
                let hit: FVector =
                    std::array::from_fn(|axis| start[axis] + unit_direction[axis] * time);
                let local_x = hit[0] / self.scale[0];
                let local_y = hit[1] / self.scale[1];
                let epsilon = 1e-4;
                let hx = self
                    .get_height_at_local([local_x + epsilon, local_y])
                    .unwrap_or(0.)
                    - self
                        .get_height_at_local([local_x - epsilon, local_y])
                        .unwrap_or(0.);
                let hy = self
                    .get_height_at_local([local_x, local_y + epsilon])
                    .unwrap_or(0.)
                    - self
                        .get_height_at_local([local_x, local_y - epsilon])
                        .unwrap_or(0.);
                let normal_raw: FVector = [
                    -hx * self.scale[2] / (2. * epsilon * self.scale[0]),
                    -hy * self.scale[2] / (2. * epsilon * self.scale[1]),
                    1.,
                ];
                let normal_length = normal_raw[0].hypot(normal_raw[1]).hypot(normal_raw[2]);
                let normal = normal_raw.map(|value| value / normal_length);
                let cell_x = (local_x.floor() as i32).clamp(0, self.num_cols as i32 - 2);
                let cell_y = (local_y.floor() as i32).clamp(0, self.num_rows as i32 - 2);
                let face_index = cell_y * (self.num_cols as i32 - 1) + cell_x;
                return Ok(Some((time, hit, normal, face_index)));
            }
            previous_t = t;
            previous_signed = signed;
        }
        Ok(None)
    }
}
