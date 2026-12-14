use crate::material_compiler::{FMaterialCompiler, FMaterialProgram};
use core_uobject::package::FPackage;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use ue_core::paths::FPaths;

pub struct FParticleMeshRenderData {
    pub mesh: crate::mesh::FMeshDescription,
    pub program: Arc<FMaterialProgram>,
}

impl FParticleMeshRenderData {
    /// Resolve original engine and project packages through their declared mounts.
    fn resolve(content: &Path, name: &str) -> Result<Option<PathBuf>, String> {
        if name.starts_with("/Game/") {
            FPaths::game_asset(content, name)
                .map(Some)
                .map_err(|e| format!("Particle game asset {name}: {e}"))
        } else {
            FPaths::engine_asset(content, name)
                .map_err(|e| format!("Particle engine asset {name}: {e}"))
        }
    }
    /// Decode the source LOD once and retain its imported UV and normal streams.
    fn geometry(content: &Path, name: &str) -> Result<crate::mesh::FMeshDescription, String> {
        let file = Self::resolve(content, name)
            .map_err(|e| format!("Resolve mesh: {e}"))?
            .ok_or_else(|| format!("Missing particle mesh {name}"))?;
        let bytes =
            std::fs::read(&file).map_err(|e| format!("Read mesh {}: {e}", file.display()))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Mesh package {name}: {e}"))?;
        let (mesh, _) = crate::mesh::load_source_model(&bytes, &package)
            .map_err(|e| format!("Particle geometry {name}: {e}"))?;
        if mesh.triangles.is_empty()
            || mesh.triangles.len() != mesh.uv0.len()
            || mesh
                .triangles
                .iter()
                .flatten()
                .any(|&i| i >= mesh.positions.len())
        {
            return Err(format!("Malformed particle mesh {name}"));
        }
        Ok(mesh)
    }
    /// Compile the override material against the actual emitter mesh.
    pub(super) fn load(content: &Path, name: &str, material: &str) -> Result<Self, String> {
        let mesh = Self::geometry(content, name).map_err(|e| format!("Particle mesh: {e}"))?;
        let resolve = |path: &str| Self::resolve(content, path);
        let path = resolve(material)
            .map_err(|e| format!("Resolve particle surface: {e}"))?
            .ok_or_else(|| format!("Missing material {material}"))?;
        let bytes = std::fs::read(&path)
            .map_err(|e| format!("Read particle material {}: {e}", path.display()))?;
        let package =
            FPackage::read(&bytes).map_err(|e| format!("Particle material package: {e}"))?;
        let program = FMaterialCompiler::compile_particle(&bytes, &package, &resolve)
            .map_err(|e| format!("Compile {material}: {e}"))?;
        Ok(Self {
            mesh,
            program: Arc::new(program),
        })
    }
}
