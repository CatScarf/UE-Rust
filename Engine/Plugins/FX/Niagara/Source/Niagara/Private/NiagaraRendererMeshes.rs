use crate::FMeshParticle;
use core_uobject::package::FPackage;
use rhi::{FRHIMeshBatch, FRHIMeshSection, FRHIMeshTexture, FSimpleElementVertex};
use std::{collections::BTreeMap, path::Path, sync::Arc};
use ue_core::paths::FContentMounts;
use ue_engine::material_compiler::FMaterialCompiler;

struct FMeshData {
    vertices: Vec<([f32; 3], [f32; 2])>,
    texture: Arc<FRHIMeshTexture>,
    clip: Option<f32>,
}

impl FMeshData {
    /// Read a mounted mesh or material package with its original import table.
    fn read(mounts: &FContentMounts, path: &str) -> Result<(Vec<u8>, FPackage), String> {
        let file = mounts
            .resolve(path)
            .map_err(|e| format!("Resolve {path}: {e}"))?
            .ok_or_else(|| format!("Missing {path}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {path}: {e}"))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Package {path}: {e}"))?;
        Ok((bytes, package))
    }

    /// Compile a single-section particle mesh with independent base color and opacity roots.
    fn load(content: &Path, path: &str) -> Result<Self, String> {
        let mounts = FContentMounts::read(content).map_err(|e| format!("Particle mounts: {e}"))?;
        let (bytes, package) =
            Self::read(&mounts, path).map_err(|e| format!("Mesh source: {e}"))?;
        let (mesh, slots) = ue_engine::mesh::load_source_model(&bytes, &package)
            .map_err(|e| format!("Particle geometry: {e}"))?;
        let [slot] = slots.as_slice() else {
            return Err(format!(
                "Unsupported particle material count {}",
                slots.len()
            ));
        };
        let material = slot
            .interface
            .as_deref()
            .ok_or("Missing particle material")?;
        let (data, pkg) =
            Self::read(&mounts, material).map_err(|e| format!("Mesh material: {e}"))?;
        let resolve = |key: &str| {
            mounts
                .resolve(key)
                .map_err(|e| format!("Material input {key}: {e}"))
        };
        let color = FMaterialCompiler::vertex_colors(&data, &pkg, &[], &resolve)
            .map_err(|e| format!("Particle color {material}: {e}"))?;
        let mask = FMaterialCompiler::opacity_mask(&data, &pkg, &resolve)
            .map_err(|e| format!("Particle opacity {material}: {e}"))?;
        let texture = color
            .mesh_texture(mask.as_ref().map(|m| &m.0))
            .map_err(|e| format!("Bake {material}: {e}"))?;
        if mesh.triangles.is_empty() || mesh.triangles.len() != mesh.uv0.len() {
            return Err("Invalid particle UV stream".into());
        }
        let mut vertices = Vec::with_capacity(mesh.triangles.len() * 3);
        for (face, uv) in mesh.triangles.iter().zip(mesh.uv0) {
            for (&index, coord) in face.iter().zip(uv) {
                let position = *mesh.positions.get(index).ok_or("Bad mesh vertex index")?;
                vertices.push((position, coord));
            }
        }
        Ok(Self {
            vertices,
            clip: mask.map(|m| m.1),
            texture: Arc::new(FRHIMeshTexture {
                extent: texture.extent,
                levels: texture.mips,
            }),
        })
    }
}

#[derive(Default)]
pub struct FNiagaraRendererMeshes {
    data: BTreeMap<String, FMeshData>,
}

impl FNiagaraRendererMeshes {
    /// Append camera-relative particles to the same reversed-Z stream as the player and level.
    pub fn append<'a>(
        &mut self,
        content: &Path,
        origin: [f32; 3],
        particles: impl Iterator<Item = FMeshParticle<'a>>,
        frame: &mut FRHIMeshBatch,
    ) -> Result<(), String> {
        let FRHIMeshBatch {
            vertices,
            indices,
            sections,
        } = frame;
        for particle in particles {
            if !self.data.contains_key(particle.mesh) {
                let mesh = FMeshData::load(content, particle.mesh)
                    .map_err(|e| format!("Mesh {}: {e}", particle.mesh))?;
                self.data.insert(particle.mesh.to_owned(), mesh);
            }
            let mesh = self
                .data
                .get(particle.mesh)
                .ok_or("Missing particle stream")?;
            let first =
                u32::try_from(indices.len()).map_err(|e| format!("Particle section start: {e}"))?;
            let count = mesh
                .vertices
                .len()
                .checked_mul(particle.count)
                .filter(|n| *n <= 1 << 22)
                .ok_or("Excessive particle geometry")?;
            let color = particle
                .color
                .map(|c| (c.clamp(0., 1.) * 255.).round() as u8);
            for _ in 0..particle.count {
                for &(point, uv) in &mesh.vertices {
                    let world = particle.transform.position(point.map(f64::from));
                    let position =
                        std::array::from_fn(|i| (world[i] - f64::from(origin[i])) as f32);
                    indices.push(
                        u32::try_from(vertices.len())
                            .map_err(|e| format!("Particle vertex: {e}"))?,
                    );
                    vertices.push(FSimpleElementVertex {
                        position,
                        uv,
                        color,
                        id: [0; 4],
                    });
                }
            }
            sections.push(FRHIMeshSection {
                particle: None,
                first,
                count: count as u32,
                texture: Some(mesh.texture.clone()),
                blend: mesh
                    .clip
                    .map_or(rhi::ERHIMeshBlend::Opaque, rhi::ERHIMeshBlend::Masked),
            });
        }
        Ok(())
    }
}
