use super::{FMeshDescription, FStaticMeshInstance, FTangentTriangle, Triangle};
use crate::{
    spline_mesh_component::USplineMeshComponent,
    spline_mesh_scene_proxy_desc::FSplineMeshSceneProxyDesc,
};
use ue_core::transform::FTransform;

pub(super) struct FSplineMeshSource {
    pub component: Box<USplineMeshComponent>,
    pub mesh: FMeshDescription,
}

impl FSplineMeshSource {
    /// Rebuild only the affected triangle interval from immutable, undeformed source data.
    pub(super) fn apply(
        &self,
        changes: &USplineMeshComponent,
        parent: FTransform,
        pose: FTransform,
        faces: &mut [Triangle],
        normals: &mut [Triangle],
        tangents: &mut [FTangentTriangle],
    ) -> Result<(), String> {
        let mut params = changes.clone();
        params.inherit(&self.component);
        let desc = FSplineMeshSceneProxyDesc::new(&params, &self.mesh)
            .map_err(|e| format!("Animated spline range: {e}"))?;
        let mesh = desc
            .deform(&self.mesh)
            .map_err(|e| format!("Animated spline mesh: {e}"))?;
        if faces.len() != mesh.triangles.len() {
            return Err("Changed spline topology".into());
        }
        for (face, indices) in faces.iter_mut().zip(&mesh.triangles) {
            *face = indices.map(|i| {
                parent
                    .position(pose.position(mesh.positions[i].map(f64::from)))
                    .map(|v| v as f32)
            });
        }
        if !mesh.normals.is_empty() {
            if normals.len() != faces.len() {
                return Err("Changed spline normals".into());
            }
            let axes = FStaticMeshInstance::world_normals(&mesh.normals, pose);
            normals.copy_from_slice(&FStaticMeshInstance::world_normals(&axes, parent));
        }
        if !mesh.tangents.is_empty() {
            if tangents.len() != faces.len() {
                return Err("Changed spline tangents".into());
            }
            let axes = FStaticMeshInstance::world_tangents(&mesh.tangents, pose);
            tangents.copy_from_slice(&FStaticMeshInstance::world_tangents(&axes, parent));
        }
        Ok(())
    }
}
