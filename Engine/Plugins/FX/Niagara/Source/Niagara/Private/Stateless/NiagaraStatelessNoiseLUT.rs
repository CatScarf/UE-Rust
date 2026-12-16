use crate::simplex_noise::jacobian_simplex_alu;
use std::sync::OnceLock;

/// Precomputed curl-noise direction field used by stateless Niagara modules.
pub struct FNoiseLUT {
    lut_rows: u32,
    lut_row_width: u32,
    field_travel_speed: f32,
    cpu_data: Vec<[f32; 3]>,
}

impl FNoiseLUT {
    /// Build a noise direction LUT by integrating rotated simplex-noise Jacobians.
    pub fn new(rows: u32, row_width: u32, in_field_travel_speed: f32) -> Self {
        let mut cpu_data = vec![[0.0f32; 3]; (rows * row_width) as usize];
        for row in 0..rows {
            let f_row = row as f32 - rows as f32 * 0.5;
            let mut sample_position = [f_row, f_row * 3.0, f_row * 9.0];
            let mut position_offset = [0.0f32; 3];
            let row_offset = (row * row_width) as usize;
            cpu_data[row_offset] = position_offset;
            for column in 1..row_width {
                let jacobian = jacobian_simplex_alu(sample_position);
                let dir = [
                    jacobian.element(1, 2) - jacobian.element(2, 1),
                    jacobian.element(2, 0) - jacobian.element(0, 2),
                    jacobian.element(0, 1) - jacobian.element(1, 0),
                ];
                let length = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
                let dir = if length > 0.0 {
                    [dir[0] / length, dir[1] / length, dir[2] / length]
                } else {
                    [0.0f32; 3]
                };
                sample_position[0] += dir[0] * in_field_travel_speed;
                sample_position[1] += dir[1] * in_field_travel_speed;
                sample_position[2] += dir[2] * in_field_travel_speed;
                position_offset[0] += dir[0];
                position_offset[1] += dir[1];
                position_offset[2] += dir[2];
                cpu_data[row_offset + column as usize] = position_offset;
            }
        }
        Self {
            lut_rows: rows,
            lut_row_width: row_width,
            field_travel_speed: in_field_travel_speed,
            cpu_data,
        }
    }

    /// Return the number of LUT rows.
    pub fn get_num_rows(&self) -> u32 {
        self.lut_rows
    }

    /// Return the number of samples per LUT row.
    pub fn get_row_width(&self) -> u32 {
        self.lut_row_width
    }

    /// Return the field travel speed used while building the LUT.
    pub fn get_field_travel_speed(&self) -> f32 {
        self.field_travel_speed
    }

    /// Return the CPU-side direction field.
    pub fn get_cpu_data(&self) -> &[[f32; 3]] {
        &self.cpu_data
    }

    /// Return the process-wide 32 by 64 noise LUT.
    pub fn get_global_lut() -> &'static Self {
        static GLOBAL_LUT: OnceLock<FNoiseLUT> = OnceLock::new();
        GLOBAL_LUT.get_or_init(|| Self::new(32, 64, 0.1))
    }
}
