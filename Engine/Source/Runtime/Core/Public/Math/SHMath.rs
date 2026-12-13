#[derive(Clone, Debug, Default)]
pub struct FSHVectorRGB3 {
    pub coefficients: [[f32; 3]; 9],
}

impl FSHVectorRGB3 {
    /// Evaluate the real polynomial basis through degree two for a unit direction.
    fn basis([x, y, z]: [f32; 3]) -> [f32; 9] {
        [
            1.,
            x,
            y,
            z,
            x * y,
            y * z,
            3. * z * z - 1.,
            x * z,
            x * x - y * y,
        ]
    }

    /// Project one solid angle into cosine-convolved RGB coefficients divided by pi.
    pub fn add_diffuse(&mut self, direction: [f32; 3], radiance: [f32; 3], solid_angle: f32) {
        let scales = [1., 2., 2., 2., 3.75, 3.75, 0.3125, 3.75, 0.9375];
        let weight = solid_angle / (4. * std::f32::consts::PI);
        for ((rgb, scale), basis) in self
            .coefficients
            .iter_mut()
            .zip(scales)
            .zip(Self::basis(direction))
        {
            for (dst, color) in rgb.iter_mut().zip(radiance) {
                *dst += weight * scale * basis * color;
            }
        }
    }

    /// Recover diffuse radiance for a unit surface normal.
    pub fn diffuse(&self, normal: [f32; 3]) -> [f32; 3] {
        let mut result = [0_f32; 3];
        for (rgb, basis) in self.coefficients.iter().zip(Self::basis(normal)) {
            for (dst, color) in result.iter_mut().zip(rgb) {
                *dst += basis * color;
            }
        }
        result.map(|c| c.max(0.))
    }
}
