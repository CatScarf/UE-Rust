#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLinearColor(pub [f32; 4]);

impl FLinearColor {
    /// Quantize linear light into sRGB bytes with a linear alpha channel.
    pub fn to_bgra(self) -> [u8; 4] {
        let [r, g, b, a] = self.0;
        let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        let [blue, green, red] = [b, g, r].map(|v| {
            byte(if v <= 0.0031308 {
                v * 12.92
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            })
        });
        [blue, green, red, byte(a)]
    }

    /// Decode sRGB channels from a serialized little-endian FColor, preserving linear alpha.
    pub fn from_bgra([b, g, r, a]: [u8; 4]) -> Self {
        let [red, green, blue] = [r, g, b].map(|c| {
            let v = f32::from(c) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        Self([red, green, blue, f32::from(a) / 255.])
    }

    /// Evaluate the Krystek Planckian locus in CIE 1960 UCS at unit luminance.
    pub fn from_temperature(kelvin: f32) -> Self {
        Self::planckian(kelvin.clamp(1000., 15000.))
    }

    /// Convert material temperatures to radiance with fourth-power intensity scaling.
    pub fn black_body(kelvin: f32) -> Self {
        let [r, g, b, _] = Self::planckian(kelvin).0;
        let intensity = (kelvin / 2500.).powi(4);
        Self([r * intensity, g * intensity, b * intensity, 1.])
    }

    /// Project a temperature on the Planckian locus into linear sRGB.
    fn planckian(kelvin: f32) -> Self {
        let t = f64::from(kelvin) / 1000.;
        let ratio = |[a, b, c, d, e]: [f64; 5]| (a + t * (b + t * c)) / (1. + t * (d + t * e));
        let u = ratio([
            0.860117757,
            0.154118254,
            0.128641212,
            0.842420235,
            0.708145163,
        ]);
        let v = ratio([
            0.317398726,
            0.0422806245,
            0.0420481691,
            -0.0289741816,
            0.161456053,
        ]);
        let xyz = [1.5 * u / v, 1., (2. - 0.5 * u) / v - 5.];
        let [r, g, b] = [
            [3.2404542, -1.5371385, -0.4985314],
            [-0.969266, 1.8760108, 0.041556],
            [0.0556434, -0.2040259, 1.0572252],
        ]
        .map(|row| {
            row.into_iter()
                .zip(xyz)
                .map(|(a, b)| a * b)
                .sum::<f64>()
                .max(0.) as f32
        });
        Self([r, g, b, 1.])
    }
}
