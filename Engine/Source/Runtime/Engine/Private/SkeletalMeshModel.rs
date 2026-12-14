use crate::skeletal_mesh::USkeletalMesh;
use core_uobject::package::FPackage;

#[path = "SkeletalMeshLODModel.rs"]
mod lod;
pub use lod::{FSkelMeshSection, FSkeletalMeshLODModel, FSoftSkinVertex};

pub struct FSkeletalMeshModel {
    pub mesh: USkeletalMesh,
    pub lod_count: usize,
    pub lod0: FSkeletalMeshLODModel,
}

impl FSkeletalMeshModel {
    /// Read the highest-detail imported geometry on demand, keeping header-only loads cheap.
    pub fn read(bytes: &[u8], pkg: &FPackage) -> Result<Self, String> {
        let (mesh, mut data) =
            USkeletalMesh::read_header(bytes, pkg).map_err(|e| format!("Mesh header: {e}"))?;
        lod::editor_flags(&mut data).map_err(|e| format!("Imported model: {e}"))?;
        let lod_count = data
            .count("LOD models")
            .map_err(|e| format!("LOD count: {e}"))?;
        if lod_count == 0 {
            return Err(format!("{} has no imported LODs", mesh.name));
        }
        let wire = pkg.summary.fortnite_main.is_some_and(|v| v >= 273);
        let lod0 = FSkeletalMeshLODModel::read(
            &mut data,
            wire,
            mesh.reference_skeleton.raw_count(),
            mesh.materials.len(),
        )
        .map_err(|e| format!("{} LOD0: {e}", mesh.name))?;
        Ok(Self {
            mesh,
            lod_count,
            lod0,
        })
    }
}
