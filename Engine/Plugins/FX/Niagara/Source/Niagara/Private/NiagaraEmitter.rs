use super::{FSystemAsset, Tag, parameters::FNiagaraParameterStore};
use ue_core::{archive::FArchive, transform::FVector};

pub struct FMeshRenderer {
    pub mesh: String,
    pub scale: FVector,
    pub rotation: FVector,
    pub pivot: FVector,
}

pub struct FVersionedNiagaraEmitterData {
    pub name: String,
    pub burst_time: f32,
    pub count: usize,
    pub lifetime: f32,
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub renderers: Vec<FMeshRenderer>,
}

impl<'a> FSystemAsset<'a> {
    /// Select an explicitly pinned version or the emitter's exposed version.
    fn version(&self, h: &[Tag<'a>]) -> Result<Vec<Tag<'a>>, String> {
        let pkg = &self.package;
        let handle = super::nested(pkg, h, "VersionedInstance")
            .map_err(|e| format!("Emitter handle: {e}"))?;
        let id = super::reference(&handle, "Emitter").map_err(|e| format!("Emitter link: {e}"))?;
        let fields = self
            .export(id, "NiagaraEmitter")
            .map_err(|e| format!("Emitter data: {e}"))?;
        let mut guid =
            super::guid(&handle, "Version").map_err(|e| format!("Instance version: {e}"))?;
        if guid == [0; 4] {
            guid = super::guid(&fields, "ExposedVersion")
                .map_err(|e| format!("Published version: {e}"))?
        }
        for v in super::rows(pkg, &fields, "VersionData", "VersionedNiagaraEmitterData")
            .map_err(|e| format!("Version list: {e}"))?
        {
            let version =
                super::nested(pkg, &v, "Version").map_err(|e| format!("Asset version: {e}"))?;
            if super::guid(&version, "VersionGuid").map_err(|e| format!("Emitter version: {e}"))?
                == guid
            {
                return Ok(v);
            }
        }
        Err(format!("Missing version {guid:?}"))
    }

    /// Bind rapid iteration constants from the script referenced by this version.
    fn parameters(&self, v: &[Tag<'a>], stage: &str) -> Result<FNiagaraParameterStore<'a>, String> {
        let fields = super::nested(&self.package, v, stage)
            .map_err(|e| format!("Script properties: {e}"))?;
        let id = super::reference(&fields, "Script").map_err(|e| format!("Script link: {e}"))?;
        let script = self
            .export(id, "NiagaraScript")
            .map_err(|e| format!("Script {stage}: {e}"))?;
        FNiagaraParameterStore::read(&self.package, &script)
            .map_err(|e| format!("{stage} parameters: {e}"))
    }

    /// Read a mesh renderer's double-precision transform channel.
    fn vector(row: &[Tag<'a>], key: &str) -> Result<FVector, String> {
        let tag = super::field(row, key).map_err(|e| format!("Mesh transform: {e}"))?;
        let v: FVector = FArchive::new(tag.data)
            .doubles()
            .map_err(|e| format!("Mesh {key}: {e}"))?;
        if v.iter().any(|x| !x.is_finite()) {
            return Err(format!("Invalid mesh {key}"));
        }
        Ok(v)
    }

    /// Resolve mesh renderer references through the selected emitter version.
    fn renderers(&self, v: &[Tag<'a>]) -> Result<Vec<FMeshRenderer>, String> {
        let indices =
            super::field(v, "RendererProperties").map_err(|e| format!("Renderers: {e}"))?;
        let mut ar = FArchive::new(indices.data);
        let mut result = Vec::new();
        for _ in 0..ar
            .count("renderers")
            .map_err(|e| format!("Renderer count: {e}"))?
        {
            let id = ar
                .i32("renderer")
                .map_err(|e| format!("Renderer index: {e}"))?;
            let r = self
                .export(id, "NiagaraMeshRendererProperties")
                .map_err(|e| format!("Mesh renderer: {e}"))?;
            let meshes = super::rows(
                &self.package,
                &r,
                "Meshes",
                "NiagaraMeshRendererMeshProperties",
            )
            .map_err(|e| format!("Renderer meshes: {e}"))?;
            let [row] = meshes.as_slice() else {
                return Err("Expected a single fixed mesh per renderer".into());
            };
            let mesh = super::reference(row, "Mesh").map_err(|e| format!("Particle mesh: {e}"))?;
            let path = self
                .package
                .imported_package(mesh)
                .map_err(|e| format!("Mesh import: {e}"))?
                .ok_or("Unresolved mesh import")?;
            result.push(FMeshRenderer {
                mesh: path.to_owned(),
                scale: Self::vector(row, "Scale").map_err(|e| format!("Mesh scale: {e}"))?,
                rotation: Self::vector(row, "Rotation")
                    .map_err(|e| format!("Mesh rotation: {e}"))?,
                pivot: Self::vector(row, "PivotOffset").map_err(|e| format!("Mesh pivot: {e}"))?,
            })
        }
        Ok(result)
    }

    /// Bind a deterministic CPU burst with uniform lifetime and stationary mesh particles.
    pub(super) fn emitter(
        &self,
        h: &[Tag<'a>],
        label: &str,
    ) -> Result<FVersionedNiagaraEmitterData, String> {
        let v = self
            .version(h)
            .map_err(|e| format!("Choose version: {e}"))?;
        let target = super::name(&self.package, &v, "SimTarget")
            .map_err(|e| format!("Simulation target: {e}"))?;
        if !target.ends_with("::CPUSim") {
            return Err(format!("Unsupported target {target}"));
        }
        let update = self
            .parameters(&v, "EmitterUpdateScriptProps")
            .map_err(|e| format!("Update stage: {e}"))?;
        let spawn = self
            .parameters(&v, "SpawnScriptProps")
            .map_err(|e| format!("Spawn stage: {e}"))?;
        let burst = |field: &str| format!("Constants.{label}.SpawnBurst_Instantaneous.{field}");
        let init = |field: &str| format!("Constants.{label}.InitializeParticle.{field}");
        let count = update
            .integer(&burst("Spawn Count"))
            .map_err(|e| format!("Burst size: {e}"))?;
        let probability = update
            .scalar(&burst("Spawn Probability"))
            .map_err(|e| format!("Probability: {e}"))?;
        let burst_time = update
            .scalar(&burst("Spawn Time"))
            .map_err(|e| format!("Burst time: {e}"))?;
        let lifetime = spawn
            .scalar(&init("Lifetime"))
            .map_err(|e| format!("Particle lifetime: {e}"))?;
        if !(0..=65536).contains(&count) || probability != 1. || burst_time < 0. || lifetime <= 0. {
            return Err(format!(
                "Invalid or unsupported burst {count} at {burst_time} with probability {probability}, lifetime {lifetime}"
            ));
        }
        Ok(FVersionedNiagaraEmitterData {
            name: label.to_owned(),
            burst_time,
            count: count as usize,
            lifetime,
            color: spawn
                .values(&init("Color"), "LinearColor")
                .map_err(|e| format!("Initial color: {e}"))?,
            position: spawn
                .values(&init("Position Offset"), "Vector3f")
                .map_err(|e| format!("Initial offset: {e}"))?,
            renderers: self
                .renderers(&v)
                .map_err(|e| format!("Emitter renderers: {e}"))?,
        })
    }
}
