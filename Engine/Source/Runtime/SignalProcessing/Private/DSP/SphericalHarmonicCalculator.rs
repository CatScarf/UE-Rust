use std::f32::consts::PI;

/// Maximum supported order for AmbiX channel gain computation.
pub const MAX_AMBIX_ORDER: i32 = 32;

/// Four-by-four row-major matrix used by first-order rotation generation.
pub type FMatrix = [[f32; 4]; 4];

/// Spherical harmonic basis and rotation calculator.
pub struct FSphericalHarmonicCalculator;

impl FSphericalHarmonicCalculator {
    /// Return the number of ambisonic channels for an order.
    pub fn order_to_num_channels(in_order: i32) -> i64 {
        assert!(in_order >= 0, "Ambisonic order must be non-negative");
        (in_order as i64 + 1) * (in_order as i64 + 1)
    }

    /// Convert an ACN channel index into its order and signed degree.
    pub fn index_to_order_and_degree(in_channel_index: i32) -> Option<(i32, i32)> {
        if in_channel_index < 0 {
            return None;
        }
        let mut order = (in_channel_index as f32).sqrt().floor() as i32;
        while order * (order + 1) > in_channel_index {
            order -= 1;
        }
        let degree = in_channel_index - order * (order + 1) - order;
        Some((order, degree))
    }

    /// In-place unit-power gain normalization.
    pub fn normalize_gains(gains: &mut [f32]) {
        let sum_squares: f32 = gains.iter().map(|value| value * value).sum();
        if sum_squares.abs() > 1.0e-8 {
            let inverse_length = 1.0 / sum_squares.sqrt();
            for value in gains.iter_mut() {
                *value *= inverse_length;
            }
        }
    }

    /// Compute N3D soundfield gains for orders zero through seven.
    pub fn compute_soundfield_channel_gains(
        order: i32,
        azimuth: f32,
        elevation: f32,
        out_gains: &mut [f32],
    ) {
        assert!(
            (0..=7).contains(&order),
            "Soundfield order must be between 0 and 7"
        );
        let num_channels = Self::order_to_num_channels(order) as usize;
        assert!(
            out_gains.len() >= num_channels,
            "Output does not hold every channel"
        );
        fill_real_sh(order, azimuth, elevation, out_gains, false, false);
    }

    /// Compute AmbiX (ACN/SN3D) gains, zeroing output for invalid orders.
    pub fn compute_ambix_channel_gains(
        order: i32,
        azimuth: f32,
        elevation: f32,
        out_gains: &mut [f32],
    ) {
        if !(0..=MAX_AMBIX_ORDER).contains(&order) {
            out_gains.fill(0.0);
            return;
        }
        let num_channels = Self::order_to_num_channels(order) as usize;
        assert!(
            out_gains.len() >= num_channels,
            "Output does not hold every channel"
        );
        fill_real_sh(order, azimuth, elevation, out_gains, true, true);
    }

    /// Generate the first-order rotation matrix from radians.
    pub fn generate_first_order_rotation_matrix_given_radians(
        rot_x: f32,
        rot_y: f32,
        rot_z: f32,
    ) -> FMatrix {
        let (sin_x, cos_x) = rot_x.sin_cos();
        let (sin_y, cos_y) = rot_y.sin_cos();
        let (sin_z, cos_z) = rot_z.sin_cos();
        let mut matrix = [[0.0f32; 4]; 4];
        matrix[0][0] = 1.0;
        matrix[1][1] = cos_x * cos_z + sin_x * sin_y * sin_z;
        matrix[1][2] = -sin_x * cos_y;
        matrix[1][3] = cos_x * sin_z - sin_x * sin_y * cos_z;
        matrix[2][1] = sin_x * cos_z - cos_x * sin_y * sin_z;
        matrix[2][2] = cos_x * cos_y;
        matrix[2][3] = cos_x * sin_y * cos_z + sin_x * sin_z;
        matrix[3][1] = -cos_y * sin_z;
        matrix[3][2] = -sin_y;
        matrix[3][3] = cos_y * cos_z;
        matrix
    }

    /// Generate the first-order rotation matrix from degrees.
    pub fn generate_first_order_rotation_matrix_given_degrees(
        rot_x: f32,
        rot_y: f32,
        rot_z: f32,
    ) -> FMatrix {
        let deg_to_rad = PI / 180.0;
        Self::generate_first_order_rotation_matrix_given_radians(
            rot_x * deg_to_rad,
            rot_y * deg_to_rad,
            rot_z * deg_to_rad,
        )
    }

    /// Convert UE spherical coordinates into ambisonic coordinates.
    pub fn adjust_ue_spherical_coordinates_for_ambisonics(vector: &mut [f32; 2]) {
        vector[0] = -(vector[0] - std::f32::consts::FRAC_PI_2);
        vector.swap(0, 1);
    }
}

/// Fill ACN-ordered real spherical harmonic basis values.
fn fill_real_sh(
    order: i32,
    azimuth: f32,
    elevation: f32,
    out_gains: &mut [f32],
    sn3d: bool,
    no_condon_shortley: bool,
) {
    let sin_elevation = elevation.sin() as f64;
    let cos_elevation = elevation.cos() as f64;
    let azimuth_d = azimuth as f64;
    let mut p_mm = 1.0f64;
    for m in 0..=order {
        if m > 0 {
            p_mm *= (2 * m - 1) as f64 * cos_elevation;
        }
        let cos_m_az = (m as f64 * azimuth_d).cos();
        let sin_m_az = (m as f64 * azimuth_d).sin();
        let mut write_degree = |l: i32, p: f64| {
            let mut factorial_ratio = 1.0f64;
            for factor in l - m + 1..=l + m {
                factorial_ratio /= factor as f64;
            }
            let norm = (if m == 0 { 1.0 } else { 2.0 } * factorial_ratio).sqrt();
            let normalization = if sn3d {
                norm
            } else if m == 0 {
                ((2 * l + 1) as f64).sqrt()
            } else {
                ((2 * (2 * l + 1)) as f64 * factorial_ratio).sqrt()
            };
            let sign = if !no_condon_shortley && m % 2 != 0 {
                -1.0
            } else {
                1.0
            };
            let center = l * l + l;
            out_gains[(center + m) as usize] = (sign * normalization * p * cos_m_az) as f32;
            if m > 0 {
                out_gains[(center - m) as usize] = (sign * normalization * p * sin_m_az) as f32;
            }
        };
        write_degree(m, p_mm);
        if m < order {
            let p_prev = p_mm;
            let mut p = (2 * m + 1) as f64 * sin_elevation * p_mm;
            write_degree(m + 1, p);
            for l in m + 2..=order {
                let p_next = ((2 * l - 1) as f64 * sin_elevation * p - (l + m - 1) as f64 * p_prev)
                    / (l - m) as f64;
                p = p_next;
                write_degree(l, p);
            }
        }
    }
}
