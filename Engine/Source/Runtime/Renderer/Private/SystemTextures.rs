use rhi::{FHalfFloatLut, FIESProfileAtlas, FPreintegratedGF};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use ue_engine::{default_textures::FDefaultTextures, texture_light_profile::UTextureLightProfile};

static BRDF: OnceLock<FPreintegratedGF> = OnceLock::new();
static LTC_MAT: OnceLock<Result<Option<FHalfFloatLut>, String>> = OnceLock::new();
static LTC_AMP: OnceLock<Result<Option<FHalfFloatLut>, String>> = OnceLock::new();

pub struct FSystemTextures;

impl FSystemTextures {
    /// Share immutable environment BRDF coefficients across all renderers and viewports.
    pub fn preintegrated_gf() -> &'static FPreintegratedGF {
        BRDF.get_or_init(Self::integrate)
    }

    /// Share the GGX LTC inverse matrix LUT once loaded from engine content.
    pub fn ggx_ltc_mat() -> Result<Option<&'static FHalfFloatLut>, String> {
        LTC_MAT
            .get_or_init(|| Self::load_ltc(true))
            .as_ref()
            .map(Option::as_ref)
            .map_err(|e| format!("Load LTC matrix LUT: {e}"))
    }

    /// Share the GGX LTC amplitude LUT once loaded from engine content.
    pub fn ggx_ltc_amp() -> Result<Option<&'static FHalfFloatLut>, String> {
        LTC_AMP
            .get_or_init(|| Self::load_ltc(false))
            .as_ref()
            .map(Option::as_ref)
            .map_err(|e| format!("Load LTC amplitude LUT: {e}"))
    }

    /// Decode an engine half-float LTC lookup table into immutable RHI storage.
    fn load_ltc(matrix: bool) -> Result<Option<FHalfFloatLut>, String> {
        let Some(root) = std::env::var_os("UE_ENGINE_DIR").filter(|r| !r.is_empty()) else {
            return Ok(None);
        };
        let path = std::path::Path::new(&root);
        let data = if matrix {
            FDefaultTextures::ggx_ltc_mat(path)?
        } else {
            FDefaultTextures::ggx_ltc_amp(path)?
        };
        Ok(data.map(|d| FHalfFloatLut {
            extent: [d.width as u32, d.height as u32],
            texels: d.texels.into_boxed_slice(),
        }))
    }

    /// Pack active world IES light profiles into a deduplicated 256x1 GPU array with a content digest.
    pub fn build_ies_atlas(
        profiles: &BTreeMap<String, Arc<UTextureLightProfile>>,
    ) -> Result<(Option<FIESProfileAtlas>, BTreeMap<String, usize>), String> {
        if profiles.is_empty() {
            return Ok((None, BTreeMap::new()));
        }
        let mut slices = Vec::with_capacity(profiles.len());
        let mut indices = BTreeMap::new();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |bytes: &[u8]| {
            for &b in bytes {
                hash ^= u64::from(b);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        };
        for (slot, (name, profile)) in profiles.iter().enumerate() {
            if profile.data.width != 256 || profile.data.height != 1 {
                return Err(format!(
                    "Unsupported IES profile {name} extent {}x{}",
                    profile.data.width, profile.data.height
                ));
            }
            for &texel in &profile.data.texels {
                for bits in texel {
                    mix(&bits.to_le_bytes());
                }
            }
            indices.insert(name.clone(), slot);
            slices.push(profile.data.texels.clone().into_boxed_slice());
        }
        let atlas = FIESProfileAtlas {
            extent: [256, 1],
            slices,
            digest: hash,
        };
        Ok((Some(atlas), indices))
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
