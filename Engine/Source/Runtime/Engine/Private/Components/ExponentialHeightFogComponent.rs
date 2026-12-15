use core_uobject::property::FPropertyTag;

#[derive(Clone, Debug, core_uobject_macros::UClass)]
pub struct UExponentialHeightFogComponent {
    pub owner: usize,
    pub visible: bool,
    pub density: f32,
    pub falloff: f32,
    pub opacity: f32,
    pub start: f32,
    pub end: f32,
    pub cutoff: f32,
    pub luminance: [f32; 3],
    pub ambient: [f32; 3],
    pub volumetric: bool,
    pub distance: f32,
    pub volume_start: f32,
    pub near_fade: f32,
    pub phase_g: f32,
    pub extinction: f32,
    pub albedo: [f32; 3],
    pub emissive: [f32; 3],
}

impl UExponentialHeightFogComponent {
    /// Decode the local fog component of a partition actor.
    pub fn read(bytes: &[u8], guid: [u32; 4], owner: usize) -> Result<Self, String> {
        let fields = crate::AActor::root_fields(
            bytes,
            guid,
            "ExponentialHeightFog",
            "ExponentialHeightFogComponent",
        )
        .map_err(|e| format!("Fog root failed: {e}"))?;
        Self::from_fields(&fields, owner).map_err(|e| format!("Invalid fog settings: {e}"))
    }

    /// Apply the primary layer settings in centimetres.
    pub fn from_fields(fields: &[FPropertyTag<'_>], owner: usize) -> Result<Self, String> {
        let mut fog = Self {
            owner,
            visible: true,
            density: 0.02,
            falloff: 0.2,
            opacity: 1.,
            start: 0.,
            end: 0.,
            cutoff: 0.,
            luminance: [0.; 3],
            ambient: [1.; 3],
            volumetric: false,
            distance: 6000.,
            volume_start: 0.,
            near_fade: 0.,
            phase_g: 0.2,
            extinction: 1.,
            albedo: [1.; 3],
            emissive: [0.; 3],
        };
        for f in fields {
            let kind = f.types.first().map(String::as_str);
            let name = f.name.as_str();
            let dest = match name {
                "bVisible" | "bEnableVolumetricFog" => {
                    if kind != Some("BoolProperty") || !f.data.is_empty() {
                        return Err("Invalid fog visibility".into());
                    }
                    let enabled = f.flags & 16 != 0;
                    if name == "bVisible" {
                        fog.visible = enabled;
                    } else {
                        fog.volumetric = enabled;
                    }
                    continue;
                }
                "VolumetricFogAlbedo" => {
                    if kind != Some("StructProperty")
                        || f.types.get(1).map(String::as_str) != Some("Color")
                    {
                        return Err("Expected volumetric albedo color".into());
                    }
                    let bytes = f
                        .data
                        .try_into()
                        .map_err(|e| format!("Read volumetric fog albedo: {e}"))?;
                    let [r, g, b, _] = ue_core::color::FLinearColor::from_bgra(bytes).0;
                    fog.albedo = [r, g, b];
                    continue;
                }
                "FogInscatteringLuminance"
                | "SkyAtmosphereAmbientContributionColorScale"
                | "VolumetricFogEmissive" => {
                    if kind != Some("StructProperty")
                        || f.types.get(1).map(String::as_str) != Some("LinearColor")
                    {
                        return Err(format!("Expected {name} color"));
                    }
                    let [r, g, b, _] =
                        crate::materials::FMaterialParameterValue::components(f.data)
                            .map_err(|e| format!("Invalid {name} color: {e}"))?;
                    if name == "VolumetricFogEmissive" {
                        fog.emissive = [r, g, b];
                    } else if name == "FogInscatteringLuminance" {
                        fog.luminance = [r, g, b];
                    } else {
                        fog.ambient = [r, g, b];
                    }
                    continue;
                }
                "VolumetricFogScatteringDistribution" => &mut fog.phase_g,
                "VolumetricFogExtinctionScale" => &mut fog.extinction,
                "VolumetricFogDistance" => &mut fog.distance,
                "VolumetricFogStartDistance" => &mut fog.volume_start,
                "VolumetricFogNearFadeInDistance" => &mut fog.near_fade,
                "FogDensity" => &mut fog.density,
                "FogHeightFalloff" => &mut fog.falloff,
                "FogMaxOpacity" => &mut fog.opacity,
                "StartDistance" => &mut fog.start,
                "EndDistance" => &mut fog.end,
                "FogCutoffDistance" => &mut fog.cutoff,
                _ => continue,
            };
            if kind != Some("FloatProperty") {
                return Err(format!("Expected fog float {name}"));
            }
            *dest = f32::from_le_bytes(
                f.data
                    .try_into()
                    .map_err(|e| format!("Invalid {name}: {e}"))?,
            );
            if !dest.is_finite() || (*dest < 0. && name != "VolumetricFogScatteringDistribution") {
                return Err(format!("Invalid {name} value {dest}"));
            }
        }
        fog.phase_g = fog.phase_g.clamp(-0.99, 0.99);
        fog.opacity = fog.opacity.min(1.);
        Ok(fog)
    }

    /// Convert the layer density to the camera plane.
    pub fn density_at(&self, height: f32) -> f32 {
        self.density * 0.001 * (-self.falloff * height * 0.001).clamp(-100., 100.).exp2()
    }
}
