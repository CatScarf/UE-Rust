use super::{FParticlePackage, distribution::FRawDistribution};
use core_uobject::property::FPropertyTag;

type Scalar = FRawDistribution<1>;
type Vector = FRawDistribution<3>;

pub(super) struct FParticleBurst {
    pub count: usize,
    pub fraction: f32,
}

pub(super) struct UParticleModuleLight {
    pub color: Vector,
    pub brightness: Scalar,
    pub radius: Scalar,
    pub exponent: Scalar,
    pub inverse_squared: bool,
}

impl UParticleModuleLight {
    /// Load the payload shared by transient simple lights.
    pub(super) fn read(
        source: &FParticlePackage<'_>,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mut light = Self {
            color: Vector::constant([1.; 3]),
            brightness: Scalar::constant([1.]),
            radius: Scalar::constant([1.]),
            exponent: Scalar::constant([1.]),
            inverse_squared: true,
        };
        for field in fields {
            match field.name.as_str() {
                "ColorScaleOverLife" => {
                    light.color =
                        Vector::read(source, field).map_err(|e| format!("Light color: {e}"))?
                }
                "BrightnessOverLife" => {
                    light.brightness =
                        Scalar::read(source, field).map_err(|e| format!("Light brightness: {e}"))?
                }
                "RadiusScale" => {
                    light.radius =
                        Scalar::read(source, field).map_err(|e| format!("Light radius: {e}"))?
                }
                "LightExponent" => {
                    light.exponent =
                        Scalar::read(source, field).map_err(|e| format!("Light falloff: {e}"))?
                }
                "bUseInverseSquaredFalloff" => light.inverse_squared = field.flags & 16 != 0,
                "SpawnFraction"
                    if source
                        .scalar(field)
                        .map_err(|e| format!("Light spawn fraction: {e}"))?
                        != 1. =>
                {
                    return Err("Random light emission is unsupported".into());
                }
                _ => {}
            }
        }
        Ok(light)
    }
}

pub(super) struct UParticleEmitter {
    pub mesh: String,
    pub material: String,
    pub duration: f32,
    pub loops: usize,
    pub bursts: Vec<FParticleBurst>,
    pub lifetime: Scalar,
    pub size: Vector,
    pub size_over_life: Vector,
    pub color: Vector,
    pub alpha: Scalar,
    pub rotation: Vector,
    pub light: Option<UParticleModuleLight>,
}

impl UParticleEmitter {
    /// Bind the enabled highest detail level and its required, spawn and type-data modules.
    pub(super) fn load(
        source: &FParticlePackage<'_>,
        index: i32,
        sprites: &mut Vec<super::sprite::FSpriteEmitter>,
    ) -> Result<Option<Self>, String> {
        let (kind, emitter) = source
            .fields(index)
            .map_err(|e| format!("Emitter object: {e}"))?;
        if kind != "ParticleSpriteEmitter" {
            return Err(format!("Unsupported particle emitter {kind}"));
        }
        let levels = source
            .references(&emitter, "LODLevels")
            .map_err(|e| format!("Emitter levels: {e}"))?;
        let (kind, level) = source
            .fields(*levels.first().ok_or("No emitter levels")?)
            .map_err(|e| format!("Particle LOD: {e}"))?;
        if kind != "ParticleLODLevel" {
            return Err(format!("Invalid LOD {kind}"));
        }
        if level
            .iter()
            .any(|t| t.name == "bEnabled" && t.flags & 16 == 0)
        {
            return Ok(None);
        }
        let module = |field: &str, expected: &str| {
            let id = source
                .reference(&level, field)
                .map_err(|e| format!("Emitter {field}: {e}"))?;
            let (kind, tags) = source
                .fields(id)
                .map_err(|e| format!("Emitter {field} object: {e}"))?;
            if kind != expected {
                return Err(format!("Expected {expected}, found {kind}"));
            }
            Ok(tags)
        };
        let required = module("RequiredModule", "ParticleModuleRequired")
            .map_err(|e| format!("Required module: {e}"))?;
        let type_id = level
            .iter()
            .find(|t| t.name == "TypeDataModule")
            .map(|t| t.object_index())
            .transpose()
            .map_err(|e| format!("Emitter type: {e}"))?
            .unwrap_or(0);
        let (kind, mesh) = if type_id == 0 {
            ("", Vec::new())
        } else {
            source
                .fields(type_id)
                .map_err(|e| format!("Type module: {e}"))?
        };
        if kind != "ParticleModuleTypeDataMesh" {
            sprites.push(
                super::sprite::FSpriteEmitter::load(source, &level, &required, kind, &mesh)
                    .map_err(|e| format!("Sprite emitter: {e}"))?,
            );
            return Ok(None);
        }
        let spawn = module("SpawnModule", "ParticleModuleSpawn")
            .map_err(|e| format!("Spawn module: {e}"))?;
        let mut result = Self {
            mesh: source
                .asset(&mesh, "Mesh")
                .map_err(|e| format!("Particle mesh: {e}"))?,
            material: source
                .asset(&required, "Material")
                .map_err(|e| format!("Particle material: {e}"))?,
            duration: 1.,
            loops: 0,
            bursts: Vec::new(),
            lifetime: Scalar::constant([1.]),
            size: Vector::constant([1.; 3]),
            size_over_life: Vector::constant([1.; 3]),
            color: Vector::constant([1.; 3]),
            alpha: Scalar::constant([1.]),
            rotation: Vector::constant([0.; 3]),
            light: None,
        };
        result
            .required(source, &required)
            .map_err(|e| format!("Emitter timing: {e}"))?;
        result
            .spawn(source, &spawn)
            .map_err(|e| format!("Emitter bursts: {e}"))?;
        for module in source
            .references(&level, "Modules")
            .map_err(|e| format!("Particle modules: {e}"))?
        {
            if module != 0 {
                result
                    .apply(source, module)
                    .map_err(|e| format!("Particle module {module}: {e}"))?
            }
        }
        Ok(Some(result))
    }
    /// Read loop bounds before translating normalized burst times into seconds.
    fn required(
        &mut self,
        source: &FParticlePackage<'_>,
        tags: &[FPropertyTag<'_>],
    ) -> Result<(), String> {
        for tag in tags {
            match tag.name.as_str() {
                "EmitterDuration" => {
                    self.duration = source.scalar(tag).map_err(|e| format!("Duration: {e}"))?
                }
                "EmitterLoops" => {
                    self.loops = usize::try_from(
                        source
                            .integer(tag)
                            .map_err(|e| format!("Loop count: {e}"))?,
                    )
                    .map_err(|e| format!("Negative loop count: {e}"))?
                }
                _ => {}
            }
        }
        if self.duration <= 0. {
            return Err("Invalid emitter duration".into());
        }
        Ok(())
    }
    /// Translate deterministic Cascade bursts and reject stochastic count ranges.
    fn spawn(
        &mut self,
        source: &FParticlePackage<'_>,
        tags: &[FPropertyTag<'_>],
    ) -> Result<(), String> {
        for tag in tags {
            if tag.name == "Rate" {
                let rate = Scalar::read(source, tag).map_err(|e| format!("Spawn rate: {e}"))?;
                if !rate.is_constant(0.) {
                    return Err("Continuous particle emission is unsupported".into());
                }
            }
            if tag.name != "BurstList" {
                continue;
            }
            for row in source
                .rows(tag, "ParticleBurst")
                .map_err(|e| format!("Burst array: {e}"))?
            {
                let mut count = 0;
                let mut low = -1;
                let mut fraction = 0.;
                for field in row {
                    match field.name.as_str() {
                        "Count" => {
                            count = source
                                .integer(&field)
                                .map_err(|e| format!("Burst count: {e}"))?
                        }
                        "CountLow" => {
                            low = source
                                .integer(&field)
                                .map_err(|e| format!("Burst minimum: {e}"))?
                        }
                        "Time" => {
                            fraction = source
                                .scalar(&field)
                                .map_err(|e| format!("Burst time: {e}"))?
                        }
                        _ => {}
                    }
                }
                if !(0..=65536).contains(&count)
                    || (low >= 0 && count != low)
                    || !(0.0..=1.0).contains(&fraction)
                {
                    return Err(format!(
                        "Invalid or random burst {low}..{count} at {fraction}"
                    ));
                }
                self.bursts.push(FParticleBurst {
                    count: count as usize,
                    fraction,
                })
            }
        }
        self.bursts
            .sort_by(|a, b| a.fraction.total_cmp(&b.fraction));
        Ok(())
    }
    /// Resolve enabled update modules from the emitter's ordered module array.
    fn apply(&mut self, source: &FParticlePackage<'_>, index: i32) -> Result<(), String> {
        let (kind, tags) = source
            .fields(index)
            .map_err(|e| format!("Module {index}: {e}"))?;
        if tags
            .iter()
            .any(|t| t.name == "bEnabled" && t.flags & 16 == 0)
        {
            return Ok(());
        }
        let field = |name: &str| {
            tags.iter()
                .find(|tag| tag.name == name)
                .ok_or_else(|| format!("Missing {kind}.{name}"))
        };
        match kind {
            "ParticleModuleLifetime" => {
                self.lifetime = Scalar::read(
                    source,
                    field("Lifetime").map_err(|e| format!("Lifetime distribution: {e}"))?,
                )
                .map_err(|e| format!("Lifetime: {e}"))?
            }
            "ParticleModuleSize" => {
                self.size = Vector::read(
                    source,
                    field("StartSize").map_err(|e| format!("Size distribution: {e}"))?,
                )
                .map_err(|e| format!("Size: {e}"))?
            }
            "ParticleModuleSizeMultiplyLife" => {
                self.size_over_life = Vector::read(
                    source,
                    field("LifeMultiplier").map_err(|e| format!("Size curve: {e}"))?,
                )
                .map_err(|e| format!("Life multiplier: {e}"))?
            }
            "ParticleModuleMeshRotation" => {
                self.rotation = Vector::read(
                    source,
                    field("StartRotation").map_err(|e| format!("Rotation distribution: {e}"))?,
                )
                .map_err(|e| format!("Rotation: {e}"))?
            }
            "ParticleModuleColorOverLife" => {
                self.color = Vector::read(
                    source,
                    field("ColorOverLife").map_err(|e| format!("Color curve: {e}"))?,
                )
                .map_err(|e| format!("Color: {e}"))?;
                self.alpha = Scalar::read(
                    source,
                    field("AlphaOverLife").map_err(|e| format!("Alpha curve: {e}"))?,
                )
                .map_err(|e| format!("Opacity: {e}"))?;
            }
            "ParticleModuleLight" => {
                self.light = Some(
                    UParticleModuleLight::read(source, &tags)
                        .map_err(|e| format!("Light module: {e}"))?,
                )
            }
            _ => return Err(format!("Unsupported enabled module {kind}")),
        }
        Ok(())
    }
}
