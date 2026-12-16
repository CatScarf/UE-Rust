use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESkyAtmosphereTransformMode {
    #[default]
    PlanetTopAtAbsoluteWorldOrigin,
    PlanetTopAtComponentTransform,
    PlanetCenterAtComponentTransform,
}

impl ESkyAtmosphereTransformMode {
    /// Read the reflected enum from an uncooked component export.
    fn read(package: &FPackage, field: &FPropertyTag<'_>) -> Result<Self, String> {
        if field.data.len() != 8
            || !matches!(
                field.types.first().map(String::as_str),
                Some("EnumProperty" | "ByteProperty")
            )
        {
            return Err("Expected an atmosphere transform mode name".into());
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(field.data))
            .map_err(|e| format!("Resolve atmosphere transform mode: {e}"))?;
        match name.rsplit("::").next() {
            Some("PlanetTopAtAbsoluteWorldOrigin") => Ok(Self::PlanetTopAtAbsoluteWorldOrigin),
            Some("PlanetTopAtComponentTransform") => Ok(Self::PlanetTopAtComponentTransform),
            Some("PlanetCenterAtComponentTransform") => Ok(Self::PlanetCenterAtComponentTransform),
            _ => Err(format!("Unknown atmosphere transform mode {name}")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FTentDistribution {
    pub tip_altitude: f32,
    pub tip_value: f32,
    pub width: f32,
}

impl FTentDistribution {
    /// Apply tagged overrides without losing default values omitted by delta serialization.
    fn apply(&mut self, package: &FPackage, field: &FPropertyTag<'_>) -> Result<(), String> {
        if field.types.first().map(String::as_str) != Some("StructProperty")
            || field.types.get(1).map(String::as_str) != Some("TentDistribution")
        {
            return Err("Expected FTentDistribution".into());
        }
        let mut data = FArchive::new(field.data);
        let fields = FPropertyTag::fields(&mut data, &package.names, package.summary.ue5)
            .map_err(|e| format!("Read absorption tent fields: {e}"))?;
        if data.position != field.data.len() {
            return Err("Trailing absorption tent data".into());
        }
        for f in fields {
            let dest = match f.name.as_str() {
                "TipAltitude" => &mut self.tip_altitude,
                "TipValue" => &mut self.tip_value,
                "Width" => &mut self.width,
                _ => continue,
            };
            if f.types.first().map(String::as_str) != Some("FloatProperty") {
                return Err(format!("Expected absorption tent float {}", f.name));
            }
            *dest = USkyAtmosphereComponent::coefficient(&f.name, f.data)
                .map_err(|e| format!("Decode absorption distribution: {e}"))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, core_uobject_macros::UClass)]
pub struct USkyAtmosphereComponent {
    pub owner: usize,
    pub visible: bool,
    pub main_pass: bool,
    pub other_tent_distribution: FTentDistribution,
    pub transform_mode: ESkyAtmosphereTransformMode,
    pub trace_sample_count_scale: f32,
    pub sky_and_aerial_perspective_luminance_factor: [f32; 3],
    pub bottom_radius: f32,
    pub atmosphere_height: f32,
    pub rayleigh_height: f32,
    pub mie_height: f32,
    pub rayleigh: [f32; 3],
    pub mie: [f32; 3],
    pub absorption: [f32; 3],
    pub ozone: [f32; 3],
    pub luminance: [f32; 3],
    pub transmittance_min_light_elevation_angle: f32,
    pub anisotropy: f32,
    pub ground_albedo: [f32; 3],
    pub multi_scattering_factor: f32,
    pub height_fog_contribution: f32,
}

impl USkyAtmosphereComponent {
    /// Load the root component from a native external actor.
    pub fn read(bytes: &[u8], guid: [u32; 4], owner: usize) -> Result<Self, String> {
        let package =
            FPackage::read(bytes).map_err(|e| format!("Read sky atmosphere package: {e}"))?;
        let fields = crate::AActor::root_fields_in(
            &package,
            bytes,
            guid,
            "SkyAtmosphere",
            "SkyAtmosphereComponent",
        )
        .map_err(|e| format!("Sky atmosphere root failed: {e}"))?;
        let mut sky = Self::from_fields(&fields, owner)
            .map_err(|e| format!("Atmosphere settings failed: {e}"))?;
        for f in &fields {
            match f.name.as_str() {
                "TransformMode" => {
                    sky.transform_mode = ESkyAtmosphereTransformMode::read(&package, f)
                        .map_err(|e| format!("Read atmosphere placement: {e}"))?
                }
                "OtherTentDistribution" => sky
                    .other_tent_distribution
                    .apply(&package, f)
                    .map_err(|e| format!("Apply atmosphere absorption: {e}"))?,
                _ => {}
            }
        }
        Ok(sky)
    }

    /// Resolve optical coefficients in inverse kilometres after reading all color and scale overrides.
    pub fn from_fields(fields: &[FPropertyTag<'_>], owner: usize) -> Result<Self, String> {
        let mut sky = Self {
            owner,
            visible: true,
            main_pass: true,
            other_tent_distribution: FTentDistribution {
                tip_altitude: 25.,
                tip_value: 1.,
                width: 15.,
            },
            transform_mode: ESkyAtmosphereTransformMode::default(),
            trace_sample_count_scale: 1.,
            sky_and_aerial_perspective_luminance_factor: [1.; 3],
            bottom_radius: 6360.,
            atmosphere_height: 60.,
            rayleigh_height: 8.,
            mie_height: 1.2,
            rayleigh: [0.005802, 0.013558, 0.0331].map(|v| v / 0.0331),
            mie: [1.; 3],
            absorption: [1.; 3],
            ozone: [0.00065, 0.001881, 0.000085].map(|v| v / 0.001881),
            luminance: [1.; 3],
            transmittance_min_light_elevation_angle: -90.,
            anisotropy: 0.8,
            ground_albedo: Self::ground_color([170, 170, 170, 255]),
            multi_scattering_factor: 1.,
            height_fog_contribution: 1.,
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
                "RayleighScattering"
                | "MieScattering"
                | "MieAbsorption"
                | "OtherAbsorption"
                | "SkyLuminanceFactor"
                | "SkyAndAerialPerspectiveLuminanceFactor" => {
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
                        "SkyAndAerialPerspectiveLuminanceFactor" => {
                            &mut sky.sky_and_aerial_perspective_luminance_factor
                        }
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
                "TraceSampleCountScale" => &mut sky.trace_sample_count_scale,
                "HeightFogContribution" => &mut sky.height_fog_contribution,
                "MultiScatteringFactor" => &mut sky.multi_scattering_factor,
                "BottomRadius" => &mut sky.bottom_radius,
                "AtmosphereHeight" => &mut sky.atmosphere_height,
                "RayleighExponentialDistribution" => &mut sky.rayleigh_height,
                "MieExponentialDistribution" => &mut sky.mie_height,
                "TransmittanceMinLightElevationAngle" => {
                    &mut sky.transmittance_min_light_elevation_angle
                }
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

    /// Validate finite scalars while preserving signed solar elevation.
    fn coefficient(name: &str, bytes: &[u8]) -> Result<f32, String> {
        let value = f32::from_le_bytes(
            bytes
                .try_into()
                .map_err(|e| format!("Bad {name} bytes: {e}"))?,
        );
        if !value.is_finite() || (value < 0. && name != "TransmittanceMinLightElevationAngle") {
            return Err(format!("Invalid {name} value {value}"));
        }
        Ok(value)
    }
}
