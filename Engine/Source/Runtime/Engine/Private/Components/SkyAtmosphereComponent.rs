use core_uobject::property::FPropertyTag;

#[derive(Clone, Debug, PartialEq, core_uobject_macros::UClass)]
pub struct USkyAtmosphereComponent {
    pub owner: usize,
    pub visible: bool,
    pub main_pass: bool,
    pub bottom_radius: f32,
    pub atmosphere_height: f32,
    pub rayleigh_height: f32,
    pub mie_height: f32,
    pub rayleigh: [f32; 3],
    pub mie: [f32; 3],
    pub absorption: [f32; 3],
    pub ozone: [f32; 3],
    pub luminance: [f32; 3],
    pub anisotropy: f32,
    pub ground_albedo: [f32; 3],
    pub multi_scattering_factor: f32,
}

impl USkyAtmosphereComponent {
    /// Load the root component from a native external actor.
    pub fn read(bytes: &[u8], guid: [u32; 4], owner: usize) -> Result<Self, String> {
        let fields =
            crate::AActor::root_fields(bytes, guid, "SkyAtmosphere", "SkyAtmosphereComponent")
                .map_err(|e| format!("Sky atmosphere root failed: {e}"))?;
        Self::from_fields(&fields, owner).map_err(|e| format!("Atmosphere settings failed: {e}"))
    }

    /// Resolve optical coefficients in inverse kilometres after reading all color and scale overrides.
    pub fn from_fields(fields: &[FPropertyTag<'_>], owner: usize) -> Result<Self, String> {
        let mut sky = Self {
            owner,
            visible: true,
            main_pass: true,
            bottom_radius: 6360.,
            atmosphere_height: 60.,
            rayleigh_height: 8.,
            mie_height: 1.2,
            rayleigh: [0.005802, 0.013558, 0.0331].map(|v| v / 0.0331),
            mie: [1.; 3],
            absorption: [1.; 3],
            ozone: [0.00065, 0.001881, 0.000085].map(|v| v / 0.001881),
            luminance: [1.; 3],
            anisotropy: 0.8,
            ground_albedo: Self::ground_color([170, 170, 170, 255]),
            multi_scattering_factor: 1.,
        };
        let mut scales = [0.0331, 0.003996, 0.000444, 0.001881];
        for f in fields {
            let name = f.name.as_str();
            let kind = f.types.first().map(String::as_str);
            let dest = match name {
                "bVisible" | "bRenderInMainPass" => {
                    if kind != Some("BoolProperty") || !f.data.is_empty() {
                        return Err(format!("Invalid atmosphere flag {name}"));
                    }
                    let flag = f.flags & 16 != 0;
                    if name == "bVisible" {
                        sky.visible = flag;
                    } else {
                        sky.main_pass = flag;
                    }
                    continue;
                }
                "RayleighScattering" | "MieScattering" | "MieAbsorption" | "OtherAbsorption"
                | "SkyLuminanceFactor" => {
                    if kind != Some("StructProperty")
                        || f.types.get(1).map(String::as_str) != Some("LinearColor")
                        || f.data.len() != 16
                    {
                        return Err(format!("Expected FLinearColor for {name}"));
                    }
                    let color = match name {
                        "RayleighScattering" => &mut sky.rayleigh,
                        "MieScattering" => &mut sky.mie,
                        "MieAbsorption" => &mut sky.absorption,
                        "OtherAbsorption" => &mut sky.ozone,
                        _ => &mut sky.luminance,
                    };
                    for (channel, bytes) in color.iter_mut().zip(f.data.as_chunks::<4>().0) {
                        *channel = Self::coefficient(name, bytes)
                            .map_err(|e| format!("Invalid atmosphere color: {e}"))?;
                    }
                    continue;
                }
                "GroundAlbedo" => {
                    if kind != Some("StructProperty")
                        || f.types.get(1).map(String::as_str) != Some("Color")
                    {
                        return Err("Expected sky ground FColor".into());
                    }
                    let bgra = f
                        .data
                        .try_into()
                        .map_err(|e| format!("Decode ground color: {e}"))?;
                    sky.ground_albedo = Self::ground_color(bgra);
                    continue;
                }
                "MultiScatteringFactor" => &mut sky.multi_scattering_factor,
                "BottomRadius" => &mut sky.bottom_radius,
                "AtmosphereHeight" => &mut sky.atmosphere_height,
                "RayleighExponentialDistribution" => &mut sky.rayleigh_height,
                "MieExponentialDistribution" => &mut sky.mie_height,
                "MieAnisotropy" => &mut sky.anisotropy,
                "RayleighScatteringScale" => &mut scales[0],
                "MieScatteringScale" => &mut scales[1],
                "MieAbsorptionScale" => &mut scales[2],
                "OtherAbsorptionScale" => &mut scales[3],
                _ => continue,
            };
            if kind != Some("FloatProperty") {
                return Err(format!("Expected atmosphere float {name}"));
            }
            *dest = Self::coefficient(name, f.data)
                .map_err(|e| format!("Invalid atmosphere scalar: {e}"))?;
        }
        if [
            sky.bottom_radius,
            sky.atmosphere_height,
            sky.rayleigh_height,
            sky.mie_height,
        ]
        .contains(&0.)
            || sky.anisotropy >= 1.
        {
            return Err("Invalid atmosphere dimensions or phase".into());
        }
        for (color, scale) in [
            &mut sky.rayleigh,
            &mut sky.mie,
            &mut sky.absorption,
            &mut sky.ozone,
        ]
        .into_iter()
        .zip(scales)
        {
            for value in color {
                *value *= scale;
                if !value.is_finite() {
                    return Err("Atmosphere coefficient overflow".into());
                }
            }
        }
        Ok(sky)
    }

    /// Convert the ground reflector from serialized sRGB to linear reflectance.
    fn ground_color(bgra: [u8; 4]) -> [f32; 3] {
        let [r, g, b, _] = ue_core::color::FLinearColor::from_bgra(bgra).0;
        [r, g, b]
    }

    /// Reject malformed or negative optical coefficients.
    fn coefficient(name: &str, bytes: &[u8]) -> Result<f32, String> {
        let value = f32::from_le_bytes(
            bytes
                .try_into()
                .map_err(|e| format!("Bad {name} bytes: {e}"))?,
        );
        if !value.is_finite() || value < 0. {
            return Err(format!("Invalid {name} value {value}"));
        }
        Ok(value)
    }
}
