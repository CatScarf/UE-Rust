type Axis = [f32; 3];

/// GPU Scene instance rotation and signed scale lanes, independent of world translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FCompressedTransform(pub [u32; 4]);

impl FCompressedTransform {
    /// Project onto a basis vector in instance space.
    fn dot(a: Axis, b: Axis) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// Recover the right-handed axis before applying mirrored scales.
    fn cross([x, y, z]: Axis, [u, v, w]: Axis) -> Axis {
        [y * w - z * v, z * u - x * w, x * v - y * u]
    }

    /// Construct an orthogonal reference frame on the upper hemisphere.
    fn basis([x, y, z]: Axis) -> [Axis; 2] {
        let s = (1. + z).recip();
        let t = -x * y * s;
        [[1. - x * x * s, t, -x], [t, 1. - y * y * s, -y]]
    }

    /// Round toward positive infinity at half steps.
    fn nearest(v: f32) -> i32 {
        (v + 0.5).floor() as i32
    }

    /// Bias the two projected pole coordinates into unsigned 16-bit lanes.
    fn pole([x, y, z]: Axis) -> u32 {
        let length = x.abs() + y.abs() + z.abs();
        let pack = |value: f32| (Self::nearest(value / length * 32767.) + 32768) as u32;
        pack(x + y) | (pack(x - y) << 16)
    }

    /// Store the smaller spin coordinate and fold the other sign into the scale.
    fn spin([x, y, z]: [Axis; 3], scale: &mut Axis) -> u32 {
        let [a, b] = Self::basis(z);
        let u = Self::dot(a, x);
        let v = Self::dot(b, x);
        let swap = u.abs() < v.abs();
        let (small, large) = if swap { (u, v) } else { (v, u) };
        let sign = if large < 0. { -1. } else { 1. };
        scale[0] *= sign;
        scale[1] *= if Self::dot(y, Self::cross(z, x)) < 0. {
            -sign
        } else {
            sign
        };
        let signed = Self::nearest(small * sign * 16383. * std::f32::consts::SQRT_2);
        ((signed + 16384) as u32 & 0x7fff) | (u32::from(swap) << 15)
    }

    /// Share an eight-bit exponent and handle mantissa carry before encoding any channel.
    fn scales(scale: Axis) -> Result<[u32; 2], String> {
        let peak = scale.map(f32::abs).into_iter().fold(0., f32::max);
        let mut exponent = (peak.to_bits() >> 23) + 1;
        if !(16..=255).contains(&exponent) {
            return Err(format!("Unsupported instance scale {peak}"));
        }
        let mut factor = f32::from_bits((269 - exponent) << 23);
        if Self::nearest(peak * factor) == 32768 {
            exponent += 1;
            factor *= 0.5;
        }
        if exponent > 255 {
            return Err("Instance scale exponent overflow".into());
        }
        let [x, y, z] = scale.map(|v| (Self::nearest(v * factor) + 32768) as u32);
        Ok([x | (y << 16), z | (exponent << 16)])
    }

    /// Pack affine rows into the four GPU Scene words consumed by SM6.
    pub fn encode(mut rows: [Axis; 3]) -> Result<Self, String> {
        let mut scale = rows.map(|v| Self::dot(v, v).sqrt());
        for (axis, &length) in rows.iter_mut().zip(&scale) {
            if !length.is_finite() || length == 0. {
                return Err(format!("Invalid instance axis {axis:?}"));
            }
            *axis = axis.map(|v| v / length);
        }
        if rows[2][2] < 0. {
            rows[2] = rows[2].map(|v| -v);
            scale[2] = -scale[2];
        }
        let spin = Self::spin(rows, &mut scale);
        let [xy, ze] = Self::scales(scale).map_err(|e| format!("Pack GPU Scene scale: {e}"))?;
        Ok(Self([Self::pole(rows[2]), spin, xy, ze]))
    }

    /// Expand the quantized pole and spin into the shader's orthogonal rows.
    fn rotation(self) -> [Axis; 3] {
        let [pole, spin, _, _] = self.0;
        let [u, v] = [pole & 65535, pole >> 16].map(|n| (n as f32 - 32768.) * (1. / 32767.));
        let raw = [u + v, u - v, 2. - (u + v).abs() - (u - v).abs()];
        let inv = Self::dot(raw, raw).sqrt().recip();
        let z = raw.map(|v| v * inv);
        let [a, b] = Self::basis(z);
        let small = ((spin & 32767) as f32 - 16384.) * (std::f32::consts::FRAC_1_SQRT_2 / 16383.);
        let large = (1. - small * small).sqrt();
        let (s, t) = if spin & 32768 != 0 {
            (small, large)
        } else {
            (large, small)
        };
        let x = std::array::from_fn(|i| a[i] * s + b[i] * t);
        [x, Self::cross(z, x), z]
    }

    /// Decode scaled matrix rows using the same signed mantissa lanes as SceneData.
    pub fn decode(self) -> [Axis; 3] {
        let [_, _, xy, ze] = self.0;
        let step = f32::from_bits((ze >> 16).wrapping_sub(15) << 23);
        let scale = [xy & 65535, xy >> 16, ze & 65535].map(|m| (m as f32 - 32768.) * step);
        let rows = self.rotation();
        std::array::from_fn(|i| rows[i].map(|v| v * scale[i]))
    }
}
