/// Grain envelope generation and sampling utilities.
pub mod grain {
    use std::f32::consts::PI;

    /// Floating-point grain envelope sample array.
    pub type FEnvelope = Vec<f32>;

    /// Supported grain envelope shapes.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum EEnvelope {
        #[default]
        Gaussian,
        Triangle,
        DownwardTriangle,
        UpwardTriangle,
        ExponentialDecay,
        ExponentialAttack,
        Hann,
    }

    /// Generate an envelope of the requested shape and frame count.
    pub fn generate_envelope_data(
        in_data: &mut FEnvelope,
        in_num_frames: i32,
        in_envelope_type: EEnvelope,
    ) {
        in_data.clear();
        if in_num_frames <= 0 {
            return;
        }
        let num_frames = in_num_frames as usize;
        in_data.resize(num_frames, 0.0);
        let n = in_num_frames as f32;
        let n_1 = n - 1.0;
        match in_envelope_type {
            EEnvelope::Gaussian => {
                let denominator = 0.3 * n_1 / 2.0;
                for (index, slot) in in_data.iter_mut().enumerate() {
                    let sample = index as f32;
                    let ratio = (sample - 0.5 * n_1) / denominator;
                    *slot = (-0.5 * ratio * ratio).exp();
                }
            }
            EEnvelope::Triangle => {
                let a = 0.5 * n_1;
                for (index, slot) in in_data.iter_mut().enumerate() {
                    let sample = index as f32;
                    *slot = 1.0 - ((sample - a) / a).abs();
                }
            }
            EEnvelope::DownwardTriangle => {
                for (index, slot) in in_data.iter_mut().enumerate() {
                    *slot = 1.0 - index as f32 / n_1;
                }
            }
            EEnvelope::UpwardTriangle => {
                for (index, slot) in in_data.iter_mut().enumerate() {
                    *slot = index as f32 / n_1;
                }
            }
            EEnvelope::ExponentialDecay => {
                for (index, slot) in in_data.iter_mut().enumerate() {
                    let sample = index as f32;
                    *slot = ((sample - n + 1.0) / n_1).powf(4.0);
                }
            }
            EEnvelope::ExponentialAttack => {
                for (index, slot) in in_data.iter_mut().enumerate() {
                    *slot = (index as f32 / n_1).powf(4.0);
                }
            }
            EEnvelope::Hann => {
                for (index, slot) in in_data.iter_mut().enumerate() {
                    *slot = 0.5 - 0.5 * (2.0 * PI * index as f32 / n_1).cos();
                }
            }
        }
    }

    /// Return an interpolated envelope value at a grain fraction.
    pub fn get_value(in_grain_data: &[f32], in_fraction: f32) -> f32 {
        let num_frames = in_grain_data.len();
        if num_frames == 0 {
            return 0.0;
        }
        let frame = in_fraction * (num_frames - 1) as f32;
        let prev_index = (frame as i32).clamp(0, num_frames as i32 - 1) as usize;
        let next_index = (prev_index + 1).min(num_frames - 1);
        let alpha_index = frame - prev_index as f32;
        in_grain_data[prev_index]
            + (in_grain_data[next_index] - in_grain_data[prev_index]) * alpha_index
    }
}
