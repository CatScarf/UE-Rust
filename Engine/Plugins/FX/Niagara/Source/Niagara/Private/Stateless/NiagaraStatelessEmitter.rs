use crate::{FSystemAsset, Tag};
use ue_core::{archive::FArchive, transform::FQuat};
#[path = "NiagaraStatelessEmitterData.rs"]
mod data;
#[path = "NiagaraStatelessDistribution.rs"]
mod distribution;
#[path = "NiagaraStatelessParticleSimContext.rs"]
pub(crate) mod simulation;
pub use simulation::FParticle;

use distribution::{Range, scalar};

struct SpeedSize {
    threshold: f32,
    min: [f32; 2],
    max: [f32; 2],
    curve: Vec<[f32; 1]>,
}

pub struct UNiagaraStatelessEmitter {
    pub material: String,
    velocity_aligned: bool,
    spawn: data::FSpawnInfo,
    lifetime: Range<1>,
    size: Range<2>,
    spin: Range<1>,
    radius: Range<1>,
    speed: Range<1>,
    angle: f32,
    inner: f32,
    rotation: FQuat,
    drag: Range<1>,
    gravity: Range<3>,
    colors: Vec<[f32; 4]>,
    speed_size: Option<SpeedSize>,
    initialize: u32,
    shape: u32,
    solve: u32,
}

impl FSystemAsset<'_> {
    /// Resolve the sprite renderer's material package from the active stateless emitter.
    fn sprite_material(&self, tags: &[Tag<'_>]) -> Result<(String, bool), String> {
        let tag = crate::field(tags, "RendererProperties")
            .map_err(|e| format!("Sprite renderers: {e}"))?;
        let mut ar = FArchive::new(tag.data);
        if ar
            .count("renderers")
            .map_err(|e| format!("Count renderers: {e}"))?
            != 1
        {
            return Err("Expected one sprite renderer".into());
        }
        let id = ar
            .i32("renderer")
            .map_err(|e| format!("Sprite index: {e}"))?;
        let renderer = self
            .export(id, "NiagaraSpriteRendererProperties")
            .map_err(|e| format!("Sprite properties: {e}"))?;
        let material =
            crate::reference(&renderer, "Material").map_err(|e| format!("Sprite material: {e}"))?;
        let aligned = if renderer.iter().any(|f| f.name == "Alignment") {
            let mode = crate::name(&self.package, &renderer, "Alignment")
                .map_err(|e| format!("Read sprite alignment: {e}"))?;
            match mode.rsplit("::").next() {
                Some("Automatic" | "Unaligned") => false,
                Some("VelocityAligned") => true,
                _ => return Err(format!("Unsupported sprite alignment {mode}")),
            }
        } else {
            false
        };
        let path = self
            .package
            .imported_package(material)
            .map_err(|e| format!("Sprite import: {e}"))?
            .map(str::to_owned)
            .ok_or("Missing sprite material")?;
        Ok((path, aligned))
    }

    /// Compile active modules in serialized order, including disabled slots in the seed offsets.
    pub(super) fn stateless(&self, handle: &[Tag<'_>]) -> Result<UNiagaraStatelessEmitter, String> {
        let id = crate::reference(handle, "StatelessEmitter")
            .map_err(|e| format!("Stateless reference: {e}"))?;
        let fields = self
            .export(id, "NiagaraStatelessEmitter")
            .map_err(|e| format!("Stateless data: {e}"))?;
        let (material, velocity_aligned) = self
            .sprite_material(&fields)
            .map_err(|e| format!("Renderer: {e}"))?;
        let mut emitter = UNiagaraStatelessEmitter {
            material,
            velocity_aligned,
            spawn: self
                .spawn_info(&fields)
                .map_err(|e| format!("Spawn: {e}"))?,
            lifetime: Range::constant([1.]),
            size: Range::constant([10.; 2]),
            spin: Range::constant([0.]),
            radius: Range::constant([0.]),
            speed: Range::constant([0.]),
            angle: 0.,
            inner: 0.,
            rotation: FQuat::from_rotator([0.; 3]),
            drag: Range::constant([0.]),
            gravity: Range::constant([0.; 3]),
            colors: vec![[1.; 4]],
            speed_size: None,
            initialize: 0,
            shape: 0,
            solve: 0,
        };
        let modules = crate::field(&fields, "Modules").map_err(|e| format!("Module list: {e}"))?;
        let mut ar = FArchive::new(modules.data);
        for index in 1..=ar
            .count("modules")
            .map_err(|e| format!("Module count: {e}"))?
        {
            let id = ar
                .i32("module")
                .map_err(|e| format!("Module {index}: {e}"))?;
            let export = self
                .package
                .exports
                .get(id.wrapping_sub(1) as usize)
                .ok_or_else(|| format!("Missing module {id}"))?;
            let class = self
                .package
                .object(export.class)
                .map_err(|e| format!("Module {id} class: {e}"))?;
            let tags = self
                .export(id, class)
                .map_err(|e| format!("Module {class}: {e}"))?;
            if tags
                .iter()
                .any(|t| t.name == "bModuleEnabled" && t.flags & 16 == 0)
            {
                continue;
            }
            self.bind_module(&mut emitter, index as u32, class, &tags)
                .map_err(|e| format!("Bind {class}: {e}"))?;
        }
        if emitter.initialize == 0
            || emitter.solve == 0
            || emitter.lifetime.min[0] <= 0.
            || emitter.lifetime.max[0] < emitter.lifetime.min[0]
        {
            return Err("Invalid stateless initialization or solver".into());
        }
        Ok(emitter)
    }

    /// Read supported CPU module inputs and reject unsupported enabled operations.
    fn bind_module(
        &self,
        e: &mut UNiagaraStatelessEmitter,
        index: u32,
        class: &str,
        tags: &[Tag<'_>],
    ) -> Result<(), String> {
        match class
            .strip_prefix("NiagaraStatelessModule_")
            .ok_or("Not a stateless module")?
        {
            "InitializeParticle" => {
                e.initialize = index;
                e.lifetime = self
                    .distribution(tags, "LifetimeDistribution", [1.])
                    .map_err(|e| format!("Lifetime: {e}"))?;
                e.size = self
                    .distribution(tags, "SpriteSizeDistribution", [10.; 2])
                    .map_err(|e| format!("Initial size: {e}"))?;
                e.spin = self
                    .distribution(tags, "SpriteRotationDistribution", [0.])
                    .map_err(|e| format!("Initial spin: {e}"))?;
            }
            "ShapeLocation" => {
                if tags.iter().any(|t| t.name == "ShapePrimitive")
                    && !crate::name(&self.package, tags, "ShapePrimitive")
                        .map_err(|e| format!("Shape type: {e}"))?
                        .ends_with("::Sphere")
                {
                    return Err("Unsupported spawn shape".into());
                }
                e.shape = index;
                e.radius = self
                    .distribution(tags, "SphereRadius", [0.])
                    .map_err(|e| format!("Sphere: {e}"))?;
            }
            "AddVelocity" => {
                if !crate::name(&self.package, tags, "VelocityType")
                    .map_err(|e| format!("Velocity mode: {e}"))?
                    .ends_with("::InCone")
                {
                    return Err("Expected cone velocity".into());
                }
                e.speed = self
                    .distribution(tags, "ConeVelocityDistribution", [500.])
                    .map_err(|e| format!("Cone speed: {e}"))?;
                e.angle = scalar(tags, "ConeAngle", 45.)
                    .map_err(|e| format!("Outer angle: {e}"))?
                    .to_radians()
                    * 0.5;
                e.inner = scalar(tags, "InnerCone", 0.)
                    .map_err(|e| format!("Inner angle: {e}"))?
                    .to_radians()
                    * 0.5;
                if let Some(t) = tags.iter().find(|t| t.name == "ConeRotation") {
                    if t.data.len() != 24 {
                        return Err("Unsupported cone rotation distribution".into());
                    }
                    e.rotation = FQuat::from_rotator(
                        FArchive::new(t.data)
                            .doubles()
                            .map_err(|e| format!("Cone rotation: {e}"))?,
                    );
                }
            }
            "GravityForce" => {
                e.gravity = self
                    .distribution(tags, "GravityDistribution", [0., 0., -980.])
                    .map_err(|e| format!("Gravity: {e}"))?
            }
            "Drag" => {
                e.drag = self
                    .distribution(tags, "DragDistribution", [0.])
                    .map_err(|e| format!("Drag: {e}"))?
            }
            "SolveVelocitiesAndForces" => e.solve = index,
            "ScaleColor" => {
                e.colors = self
                    .curve(tags, "ScaleDistribution")
                    .map_err(|e| format!("Scale color: {e}"))?
            }
            "ScaleSpriteSizeBySpeed" => {
                let threshold = self
                    .distribution(tags, "VelocityThreshold", [0.])
                    .map_err(|e| format!("Threshold: {e}"))?
                    .min[0];
                if threshold <= 0. {
                    return Err("Invalid velocity threshold".into());
                }
                e.speed_size = Some(SpeedSize {
                    threshold,
                    min: self
                        .distribution(tags, "MinScaleFactor", [1.; 2])
                        .map_err(|e| format!("Size lower: {e}"))?
                        .min,
                    max: self
                        .distribution(tags, "MaxScaleFactor", [1.; 2])
                        .map_err(|e| format!("Size upper: {e}"))?
                        .min,
                    curve: self
                        .curve(tags, "SampleFactorCurve")
                        .map_err(|e| format!("Speed curve: {e}"))?,
                })
            }
            _ => return Err(format!("Unsupported module {class}")),
        }
        Ok(())
    }
}
