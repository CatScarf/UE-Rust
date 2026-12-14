use super::{
    FParticlePackage,
    distribution::FRawDistribution,
    modules::{FParticleBurst, UParticleModuleLight},
};
use core_uobject::property::FPropertyTag as Tag;

type Scalar = FRawDistribution<1>;
type Vector = FRawDistribution<3>;

pub(super) struct FSpriteEmitter {
    pub material: String,
    pub ribbon: bool,
    pub local: bool,
    pub velocity_aligned: bool,
    pub initial: bool,
    pub duration: f32,
    pub loops: usize,
    pub rate: Scalar,
    pub rate_scale: Scalar,
    pub bursts: Vec<FParticleBurst>,
    pub lifetime: Scalar,
    pub size: Vector,
    pub color: Vector,
    pub alpha: Scalar,
    pub size_scale: Vector,
    pub rotation_rate: Scalar,
    pub rotation: Scalar,
    pub location: Vector,
    pub atlas: [u16; 2],
    pub interpolate: bool,
    pub sub_image: Option<Scalar>,
    pub orbit: Vec<super::orbit::UParticleModuleOrbit>,
    pub dynamic: Option<super::parameter::UParticleModuleParameterDynamic>,
    pub acceleration: [f32; 3],
    pub inherit: Vector,
    pub speed_size: Option<([f32; 2], [f32; 2])>,
    pub sphere: Option<FSphereSpawn>,
    pub light: Option<UParticleModuleLight>,
    pub collision: bool,
}

pub(super) struct FSphereSpawn {
    pub radius: Scalar,
    pub center: Vector,
    pub speed: Scalar,
    pub positive: [bool; 3],
    pub negative: [bool; 3],
    pub surface: bool,
}

/// Read an optional flag using its native module default.
pub(super) fn flag(tags: &[Tag<'_>], key: &str, default: bool) -> bool {
    tags.iter()
        .find(|t| t.name == key)
        .map_or(default, |t| t.flags & 16 != 0)
}

/// Resolve a module distribution while retaining defaults for nonserialized properties.
pub(super) fn input<const N: usize>(
    source: &FParticlePackage,
    tags: &[Tag<'_>],
    key: &str,
    default: [f32; N],
) -> Result<FRawDistribution<N>, String> {
    if let Some(tag) = tags.iter().find(|t| t.name == key) {
        FRawDistribution::read(source, tag).map_err(|e| format!("Distribution {key}: {e}"))
    } else {
        Ok(FRawDistribution::constant(default))
    }
}

/// Decode native vector channels in the source precision.
fn vector<const N: usize>(tags: &[Tag<'_>], key: &str) -> Result<[f32; N], String> {
    let t = tags
        .iter()
        .find(|t| t.name == key)
        .ok_or_else(|| format!("Missing {key}"))?;
    super::distribution::FInterpCurvePoint::channels(t)
        .map_err(|e| format!("Particle vector {key}: {e}"))
}

impl FSphereSpawn {
    /// Load the signed emission volume and optional outward velocity.
    fn read(source: &FParticlePackage, tags: &[Tag<'_>]) -> Result<Self, String> {
        let axes =
            |sign: &str| ["X", "Y", "Z"].map(|axis| flag(tags, &format!("{sign}_{axis}"), true));
        Ok(Self {
            positive: axes("Positive"),
            negative: axes("Negative"),
            surface: flag(tags, "SurfaceOnly", false),
            radius: input(source, tags, "StartRadius", [0.]).map_err(|e| format!("Radius: {e}"))?,
            center: input(source, tags, "StartLocation", [0.; 3])
                .map_err(|e| format!("Center: {e}"))?,
            speed: if flag(tags, "Velocity", false) {
                input(source, tags, "VelocityScale", [1.]).map_err(|e| format!("Velocity: {e}"))?
            } else {
                Scalar::constant([0.])
            },
        })
    }
}

impl FSpriteEmitter {
    /// Bind non-mesh renderer modules from the highest detail level.
    pub(super) fn load(
        source: &FParticlePackage,
        level: &[Tag<'_>],
        required: &[Tag<'_>],
        kind: &str,
        typed: &[Tag<'_>],
    ) -> Result<Self, String> {
        if !matches!(
            kind,
            "ParticleModuleTypeDataRibbon" | "ParticleModuleTypeDataGpu" | ""
        ) {
            return Err(format!("Unsupported emitter type {kind}"));
        }
        let spawn = source
            .reference(level, "SpawnModule")
            .map_err(|e| format!("Spawn reference: {e}"))?;
        let (_, fields) = source
            .fields(spawn)
            .map_err(|e| format!("Spawn module: {e}"))?;
        let mut result = Self {
            material: source
                .asset(required, "Material")
                .map_err(|e| format!("Sprite material: {e}"))?,
            ribbon: kind == "ParticleModuleTypeDataRibbon",
            local: flag(required, "bUseLocalSpace", false),
            initial: flag(typed, "bSpawnInitialParticle", false),
            velocity_aligned: false,
            duration: 1.,
            loops: 0,
            rate: input(source, &fields, "Rate", [0.]).map_err(|e| format!("Rate: {e}"))?,
            rate_scale: input(source, &fields, "RateScale", [1.])
                .map_err(|e| format!("Rate scale: {e}"))?,
            bursts: Vec::new(),
            lifetime: Scalar::constant([1.]),
            size: Vector::constant([1.; 3]),
            color: Vector::constant([1.; 3]),
            alpha: Scalar::constant([1.]),
            size_scale: Vector::constant([1.; 3]),
            rotation_rate: Scalar::constant([0.]),
            rotation: Scalar::constant([0.]),
            location: Vector::constant([0.; 3]),
            atlas: [1; 2],
            interpolate: false,
            sub_image: None,
            orbit: Vec::new(),
            dynamic: None,
            acceleration: [0.; 3],
            inherit: Vector::constant([0.; 3]),
            sphere: None,
            speed_size: None,
            light: None,
            collision: false,
        };
        for f in required {
            match f.name.as_str() {
                "SubImages_Horizontal" | "SubImages_Vertical" => {
                    let count = source.integer(f).map_err(|e| format!("SubUV grid: {e}"))?;
                    if !(1..=4096).contains(&count) {
                        return Err(format!("Invalid {} {count}", f.name));
                    }
                    result.atlas[usize::from(f.name == "SubImages_Vertical")] = count as u16;
                }
                "InterpolationMethod" => {
                    let method = source
                        .name(f)
                        .map_err(|e| format!("SubUV interpolation: {e}"))?;
                    result.interpolate = match method.rsplit("::").next() {
                        Some("PSUVIM_Linear_Blend") => true,
                        Some("PSUVIM_None" | "PSUVIM_Linear") => false,
                        _ => return Err(format!("Unsupported SubUV interpolation {method}")),
                    };
                }
                "ScreenAlignment" => {
                    result.velocity_aligned = source
                        .name(f)
                        .map_err(|e| format!("Alignment: {e}"))?
                        .ends_with("PSA_Velocity")
                }
                "EmitterDuration" => {
                    result.duration = source.scalar(f).map_err(|e| format!("Duration: {e}"))?
                }
                "EmitterLoops" => {
                    result.loops =
                        usize::try_from(source.integer(f).map_err(|e| format!("Loops: {e}"))?)
                            .map_err(|e| format!("Negative loops: {e}"))?
                }
                _ => {}
            }
        }
        if result.duration <= 0. {
            return Err("Invalid emitter duration".into());
        }
        if let Some(tag) = fields.iter().find(|f| f.name == "BurstList") {
            for row in source
                .rows(tag, "ParticleBurst")
                .map_err(|e| format!("Sprite bursts: {e}"))?
            {
                let mut burst = FParticleBurst {
                    count: 0,
                    fraction: 0.,
                };
                for f in row {
                    match f.name.as_str() {
                        "Count" => {
                            burst.count = usize::try_from(
                                source.integer(&f).map_err(|e| format!("Count: {e}"))?,
                            )
                            .map_err(|e| format!("Negative burst: {e}"))?
                        }
                        "Time" => {
                            burst.fraction =
                                source.scalar(&f).map_err(|e| format!("Burst time: {e}"))?
                        }
                        _ => {}
                    }
                }
                if burst.count > 65536 || !(0.0..=1.).contains(&burst.fraction) {
                    return Err("Invalid sprite burst".into());
                }
                result.bursts.push(burst);
            }
        }
        for id in source
            .references(level, "Modules")
            .map_err(|e| format!("Sprite modules: {e}"))?
        {
            if id == 0 {
                continue;
            }
            let (class, tags) = source.fields(id).map_err(|e| format!("Module {id}: {e}"))?;
            if flag(&tags, "bEnabled", true) {
                result
                    .apply(source, class, &tags)
                    .map_err(|e| format!("Module {class}: {e}"))?
            }
        }
        Ok(result)
    }

    /// Decode the simulation channels written by enabled modules.
    fn apply(
        &mut self,
        source: &FParticlePackage,
        class: &str,
        tags: &[Tag<'_>],
    ) -> Result<(), String> {
        match class {
            "ParticleModuleLifetime" => {
                self.lifetime =
                    input(source, tags, "Lifetime", [1.]).map_err(|e| format!("Lifetime: {e}"))?
            }
            "ParticleModuleSize" => {
                self.size =
                    input(source, tags, "StartSize", [1.; 3]).map_err(|e| format!("Size: {e}"))?
            }
            "ParticleModuleSizeMultiplyLife" => {
                self.size_scale = input(source, tags, "LifeMultiplier", [1.; 3])
                    .map_err(|e| format!("Size scale: {e}"))?
            }
            "ParticleModuleColorOverLife" | "ParticleModuleColor" => {
                let start = class == "ParticleModuleColor";
                self.color = input(
                    source,
                    tags,
                    if start { "StartColor" } else { "ColorOverLife" },
                    [1.; 3],
                )
                .map_err(|e| format!("Color: {e}"))?;
                self.alpha = input(
                    source,
                    tags,
                    if start { "StartAlpha" } else { "AlphaOverLife" },
                    [1.],
                )
                .map_err(|e| format!("Alpha: {e}"))?;
            }
            "ParticleModuleLight" => {
                self.light = Some(
                    UParticleModuleLight::read(source, tags).map_err(|e| format!("Light: {e}"))?,
                )
            }
            "ParticleModuleAccelerationConstant" => {
                self.acceleration =
                    vector(tags, "Acceleration").map_err(|e| format!("Acceleration: {e}"))?
            }
            "ParticleModuleOrbit" => self.orbit.push(
                super::orbit::UParticleModuleOrbit::read(source, tags)
                    .map_err(|e| format!("Orbit: {e}"))?,
            ),
            "ParticleModuleParameterDynamic" => {
                self.dynamic = Some(
                    super::parameter::UParticleModuleParameterDynamic::read(source, tags)
                        .map_err(|e| format!("Dynamic parameter: {e}"))?,
                )
            }
            "ParticleModuleSubUV" => {
                self.sub_image = Some(
                    input(source, tags, "SubImageIndex", [0.])
                        .map_err(|e| format!("SubUV animation: {e}"))?,
                );
            }
            "ParticleModuleLocation" => {
                self.location = input(source, tags, "StartLocation", [0.; 3])
                    .map_err(|e| format!("Initial location: {e}"))?;
            }
            "ParticleModuleRotation" => {
                self.rotation = input(source, tags, "StartRotation", [0.])
                    .map_err(|e| format!("Initial rotation: {e}"))?;
            }
            "ParticleModuleRotationRate" => {
                self.rotation_rate = input(source, tags, "StartRotationRate", [0.])
                    .map_err(|e| format!("Spin: {e}"))?
            }
            "ParticleModuleSizeScaleBySpeed" => {
                self.speed_size = Some((
                    vector(tags, "SpeedScale").map_err(|e| format!("Speed scale: {e}"))?,
                    vector(tags, "MaxScale").map_err(|e| format!("Speed limit: {e}"))?,
                ))
            }
            "ParticleModuleVelocityInheritParent" => {
                self.inherit = input(source, tags, "Scale", [1.; 3])
                    .map_err(|e| format!("Inherited velocity: {e}"))?
            }
            "ParticleModuleLocationPrimitiveSphere" => {
                self.sphere =
                    Some(FSphereSpawn::read(source, tags).map_err(|e| format!("Sphere: {e}"))?)
            }
            "ParticleModuleCollisionGPU" => self.collision = true,
            _ => return Err(format!("Unsupported sprite module {class}")),
        }
        Ok(())
    }
}
