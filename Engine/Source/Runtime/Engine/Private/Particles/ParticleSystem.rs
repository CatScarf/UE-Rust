use core_uobject::{package::FPackage, property::FPropertyTag};
use std::path::Path;
use ue_core::archive::FArchive;

#[path = "../Distributions/Distribution.rs"]
mod distribution;
#[path = "ParticleEmitterInstances.rs"]
mod instances;
#[path = "ParticleMeshEmitterInstance.rs"]
mod mesh;
#[path = "ParticleModules.rs"]
mod modules;
#[path = "ParticleModules_Orbit.rs"]
mod orbit;
#[path = "ParticleModules_Parameter.rs"]
mod parameter;
#[path = "ParticleSpriteEmitter.rs"]
mod sprite;
#[path = "ParticleSpriteEmitterInstance.rs"]
mod sprite_instance;
pub use mesh::FParticleMeshRenderData;
pub use sprite_instance::{FPlacedParticleSystem, FSpriteBatch, FSpriteParticle};
#[path = "FXSystem.rs"]
mod system;
pub use instances::{FMeshParticle, FParticleLight};
use modules::UParticleEmitter;
pub use system::FFXSystem;
pub type FParticleTemplates =
    std::collections::BTreeMap<String, Result<std::sync::Arc<UParticleSystem>, String>>;

struct FParticlePackage<'a> {
    bytes: &'a [u8],
    package: &'a FPackage,
}

impl<'a> FParticlePackage<'a> {
    /// Read a local export without confusing an imported template with an instantiated module.
    fn fields(&self, index: i32) -> Result<(&'a str, Vec<FPropertyTag<'a>>), String> {
        let export = crate::level::ULevel::export(self.package, index)
            .map_err(|e| format!("Particle export {index}: {e}"))?;
        let kind = self
            .package
            .object(export.class)
            .map_err(|e| format!("Particle type {index}: {e}"))?;
        let tags = FPropertyTag::read(self.bytes, self.package, export)
            .map_err(|e| format!("Read {kind} {index}: {e}"))?;
        Ok((kind, tags))
    }
    /// Decode tagged substructures with the source package's version gates.
    fn nested(&self, tag: &FPropertyTag<'a>) -> Result<Vec<FPropertyTag<'a>>, String> {
        FPropertyTag::fields(
            &mut FArchive::new(tag.data),
            &self.package.names,
            self.package.summary.property_version(),
        )
        .map_err(|e| format!("Read {} fields: {e}", tag.name))
    }
    /// Read the structured array payload, including optional legacy inner tags.
    fn rows(
        &self,
        tag: &FPropertyTag<'a>,
        kind: &str,
    ) -> Result<Vec<Vec<FPropertyTag<'a>>>, String> {
        tag.structures(
            &self.package.names,
            self.package.summary.property_version(),
            kind,
        )
        .map_err(|e| format!("Read {} entries: {e}", tag.name))
    }
    /// Resolve a name-valued enum without interpreting its serialized FName as an ordinal.
    fn name(&self, tag: &FPropertyTag<'_>) -> Result<String, String> {
        self.package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Read {} name: {e}", tag.name))
    }
    /// Reject invalid time and rate values before advancing a component clock.
    fn scalar(&self, tag: &FPropertyTag<'_>) -> Result<f32, String> {
        let value = f32::from_le_bytes(
            tag.data
                .try_into()
                .map_err(|e| format!("Read {} scalar: {e}", tag.name))?,
        );
        if !value.is_finite() {
            return Err(format!("Invalid {}", tag.name));
        }
        Ok(value)
    }
    /// Read a signed module integer without allowing payload truncation.
    fn integer(&self, tag: &FPropertyTag<'_>) -> Result<i32, String> {
        Ok(i32::from_le_bytes(
            tag.data
                .try_into()
                .map_err(|e| format!("Read {} integer: {e}", tag.name))?,
        ))
    }
    /// Resolve one required object field.
    fn reference(&self, tags: &[FPropertyTag<'_>], name: &str) -> Result<i32, String> {
        tags.iter()
            .find(|t| t.name == name)
            .ok_or_else(|| format!("Missing particle {name}"))?
            .object_index()
            .map_err(|e| format!("Particle {name}: {e}"))
    }
    /// Resolve an external mesh or material by its original long package name.
    fn asset(&self, tags: &[FPropertyTag<'_>], name: &str) -> Result<String, String> {
        let id = self
            .reference(tags, name)
            .map_err(|e| format!("Reference {name}: {e}"))?;
        self.package
            .imported_package(id)
            .map_err(|e| format!("Asset {name}: {e}"))?
            .map(str::to_owned)
            .ok_or_else(|| format!("Null particle {name}"))
    }
    /// Read an ordered object array and retain module order for deterministic evaluation.
    fn references(&self, tags: &[FPropertyTag<'_>], name: &str) -> Result<Vec<i32>, String> {
        let field = tags
            .iter()
            .find(|t| t.name == name)
            .ok_or_else(|| format!("Missing {name} array"))?;
        let mut ar = FArchive::new(field.data);
        let count = ar
            .count("references")
            .map_err(|e| format!("Read {name} count: {e}"))?;
        if count.checked_mul(4) != field.data.len().checked_sub(ar.position) {
            return Err(format!("Invalid {name} reference array"));
        }
        (0..count)
            .map(|i| {
                ar.i32("object")
                    .map_err(|e| format!("Particle {name}[{i}]: {e}"))
            })
            .collect()
    }
}

pub struct UParticleSystem {
    emitters: Vec<UParticleEmitter>,
    sprites: Vec<sprite::FSpriteEmitter>,
    render_data: Vec<std::sync::Arc<FParticleMeshRenderData>>,
}

impl UParticleSystem {
    /// Load enabled mesh, ribbon and sprite emitters from the original game package.
    pub fn load(content: &Path, path: &str) -> Result<Self, String> {
        let file = ue_core::paths::FPaths::game_asset(content, path)
            .map_err(|e| format!("Resolve particle system {path}: {e}"))?
            .with_extension("uasset");
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let package =
            FPackage::read(&bytes).map_err(|e| format!("Particle package {path}: {e}"))?;
        let source = FParticlePackage {
            bytes: &bytes,
            package: &package,
        };
        let asset = package
            .exports
            .iter()
            .find(|e| package.object(e.class) == Ok("ParticleSystem"))
            .ok_or_else(|| format!("No ParticleSystem in {path}"))?;
        let fields = FPropertyTag::read(&bytes, &package, asset)
            .map_err(|e| format!("System {path}: {e}"))?;
        let mut emitters = Vec::new();
        let mut sprites = Vec::new();
        for index in source
            .references(&fields, "Emitters")
            .map_err(|e| format!("System {path} emitters: {e}"))?
        {
            if index != 0
                && let Some(emitter) = UParticleEmitter::load(&source, index, &mut sprites)
                    .map_err(|e| format!("Emitter {index} in {path}: {e}"))?
            {
                emitters.push(emitter)
            }
        }
        let render_data = emitters
            .iter()
            .map(|e| {
                FParticleMeshRenderData::load(content, &e.mesh, &e.material)
                    .map(std::sync::Arc::new)
            })
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Render resources for {path}: {e}"))?;
        Ok(Self {
            emitters,
            sprites,
            render_data,
        })
    }
}
