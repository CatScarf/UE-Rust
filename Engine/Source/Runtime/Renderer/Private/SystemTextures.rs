use rhi::FPreintegratedGF;
use std::sync::OnceLock;

static BRDF: OnceLock<FPreintegratedGF> = OnceLock::new();

pub struct FSystemTextures;

impl FSystemTextures {
    /// Share immutable environment BRDF coefficients across all renderers and viewports.
    pub fn preintegrated_gf() -> &'static FPreintegratedGF {
        BRDF.get_or_init(Self::integrate)
    }

    /// Integrate the split Fresnel terms on a texel-centered view angle and roughness grid.
    fn integrate() -> FPreintegratedGF {
        let [width, height] = FPreintegratedGF::EXTENT;
        let mut texels = Vec::with_capacity((width * height) as usize);
        for row in 0..height {
            let roughness = (row as f32 + 0.5) / height as f32;
            let alpha = roughness * roughness;
            let directions = Self::half_vectors(alpha);
            for column in 0..width {
                let cosine = (column as f32 + 0.5) / width as f32;
                let [a, b] = Self::split_sum(alpha, cosine, &directions);
                let pack = |v: f32| ((v.clamp(0., 1.) * 65535.).round() as u16).to_le_bytes();
                let [r0, r1] = pack(a);
                let [g0, g1] = pack(b);
                texels.push([r0, r1, g0, g1]);
            }
        }
        FPreintegratedGF {
            texels: texels.into_boxed_slice(),
        }
    }

    /// Project a Hammersley sequence onto the tangent and normal axes shared by one GGX row.
    fn half_vectors(alpha: f32) -> [[f32; 2]; 128] {
        std::array::from_fn(|i| {
            let azimuth = std::f32::consts::TAU * i as f32 / 128.;
            let u = (i as u32).reverse_bits() as f32 / 4294967296.;
            let z = ((1. - u) / (1. + (alpha * alpha - 1.) * u)).sqrt();
            [azimuth.cos() * (1. - z * z).max(0.).sqrt(), z]
        })
    }

    /// Accumulate Smith visibility against the normal and grazing Schlick basis functions.
    fn split_sum(alpha: f32, nv: f32, directions: &[[f32; 2]]) -> [f32; 2] {
        let tangent = (1. - nv * nv).sqrt();
        let smith_view = nv * (1. - alpha) + alpha;
        let mut result = [0.; 2];
        for &[hx, nh] in directions {
            let vh = tangent * hx + nv * nh;
            let nl = 2. * vh * nh - nv;
            if nl <= 0. {
                continue;
            }
            let smith_light = nl * (1. - alpha) + alpha;
            let visibility = 0.5 / (nl * smith_view + nv * smith_light);
            let contribution = nl * visibility * (4. * vh / nh);
            let edge = 1. - vh;
            let squared = edge * edge;
            let grazing = edge * (squared * squared);
            result[0] += contribution * (1. - grazing);
            result[1] += contribution * grazing;
        }
        result.map(|value| value / directions.len() as f32)
    }
}
