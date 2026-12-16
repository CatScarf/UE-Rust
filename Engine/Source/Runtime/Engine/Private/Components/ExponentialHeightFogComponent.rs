use crate::exponential_height_fog_data::FExponentialHeightFogData;
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Clone, Debug, core_uobject_macros::UClass)]
pub struct UExponentialHeightFogComponent {
    pub owner: usize,
    pub visible: bool,
    pub render_in_main_pass: bool,
    pub visible_in_reflections: bool,
    pub visible_in_reflection_captures: bool,
    pub visible_in_real_time_sky_captures: bool,
    pub second_fog_data: FExponentialHeightFogData,
    pub directional_inscattering_exponent: f32,
    pub directional_inscattering_start_distance: f32,
    pub directional_inscattering_luminance: [f32; 3],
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
        let package = FPackage::read(bytes).map_err(|e| format!("Read height fog actor: {e}"))?;
        let fields = crate::AActor::root_fields_in(
            &package,
            bytes,
            guid,
            "ExponentialHeightFog",
            "ExponentialHeightFogComponent",
        )
        .map_err(|e| format!("Fog root failed: {e}"))?;
        Self::from_package(&package, &fields, owner)
            .map_err(|e| format!("Invalid fog settings: {e}"))
    }

    /// Resolve nested layer properties with the package that owns their name indices.
    pub fn from_package(
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
        owner: usize,
    ) -> Result<Self, String> {
        let mut fog = Self::from_fields(fields, owner)
            .map_err(|e| format!("Read fog component {owner}: {e}"))?;
        for field in fields.iter().filter(|f| f.name == "SecondFogData") {
            fog.second_fog_data
                .apply(package, field)
                .map_err(|e| format!("Read second fog layer for {owner}: {e}"))?;
        }
        Ok(fog)
    }

    /// Apply the primary layer settings in centimetres.
    pub fn from_fields(fields: &[FPropertyTag<'_>], owner: usize) -> Result<Self, String> {
        let mut fog = Self {
            owner,
            visible: true,
            render_in_main_pass: true,
            visible_in_reflections: true,
            visible_in_reflection_captures: true,
            visible_in_real_time_sky_captures: true,
            second_fog_data: FExponentialHeightFogData {
                fog_density: 0.,
                ..Default::default()
            },
            directional_inscattering_exponent: 4.,
            directional_inscattering_start_distance: 10000.,
            directional_inscattering_luminance: [0.; 3],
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
                "bVisible"
                | "bEnableVolumetricFog"
                | "bRenderInMainPass"
                | "bVisibleInReflections"
                | "bVisibleInRealTimeSkyCaptures"
                | "bVisibleInReflectionCaptures" => {
                    if kind != Some("BoolProperty") || !f.data.is_empty() {
                        return Err("Invalid fog visibility".into());
                    }
                    let enabled = f.flags & 16 != 0;
                    match name {
                        "bVisible" => fog.visible = enabled,
                        "bRenderInMainPass" => fog.render_in_main_pass = enabled,
                        "bVisibleInReflections" => fog.visible_in_reflections = enabled,
                        "bVisibleInRealTimeSkyCaptures" => {
                            fog.visible_in_real_time_sky_captures = enabled
                        }
                        "bVisibleInReflectionCaptures" => {
                            fog.visible_in_reflection_captures = enabled
                        }
                        _ => fog.volumetric = enabled,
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
                | "DirectionalInscatteringLuminance"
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
                    } else if name == "DirectionalInscatteringLuminance" {
                        fog.directional_inscattering_luminance = [r, g, b];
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
                "DirectionalInscatteringExponent" => &mut fog.directional_inscattering_exponent,
                "DirectionalInscatteringStartDistance" => {
                    &mut fog.directional_inscattering_start_distance
                }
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
        (self.density / 1000.) * (-(self.falloff / 1000.) * height).clamp(-125., 126.).exp2()
    }

    /// Reject inactive distributions before allocating or binding fog resources.
    pub fn should_render(&self) -> bool {
        self.visible
            && (self.density + self.second_fog_data.fog_density) * 1000. > 0.00001
            && self.opacity > 0.00001
    }
}
