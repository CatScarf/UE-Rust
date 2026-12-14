use rhi::{FRHIMeshPreview, FSimpleElementVertex};
use slate_core::Rect;
use std::sync::Arc;
use ue_core::transform::FTransform;
use ue_engine::{
    skeletal_mesh_model::FSkeletalMeshModel, skinned_mesh_cpu_skinning::FSkinnedMeshObjectCPUSkin,
};

pub(super) struct FSkeletalMeshPreview {
    skin: FSkinnedMeshObjectCPUSkin,
    indices: Arc<[u32]>,
    vertices: Arc<[FSimpleElementVertex]>,
    current: Option<(usize, usize)>,
    center: [f64; 3],
    radius: f64,
    pub enabled: bool,
}

impl FSkeletalMeshPreview {
    /// Retain draw indices for enabled material sections and discard the imported source buffers.
    pub fn new(model: &FSkeletalMeshModel) -> Result<Self, String> {
        let skin =
            FSkinnedMeshObjectCPUSkin::new(model).map_err(|e| format!("Skinning buffers: {e}"))?;
        let mut indices = Vec::new();
        for section in &model.lod0.sections {
            if !section.disabled {
                let first = section.base_index;
                let end = first + 3 * section.triangles;
                indices.extend_from_slice(
                    model
                        .lod0
                        .indices
                        .get(first..end)
                        .ok_or("Invalid section range")?,
                );
            }
        }
        if indices.is_empty() || model.mesh.radius <= 0. {
            return Err("Empty preview mesh or degenerate bounds".into());
        }
        Ok(Self {
            skin,
            indices: indices.into(),
            vertices: Arc::default(),
            current: None,
            center: model.mesh.origin,
            radius: model.mesh.radius,
            enabled: true,
        })
    }

    /// Encode tangent-space diagnostics or the selected mesh bone's normalized influence.
    fn refresh(
        &mut self,
        pose: usize,
        selected: usize,
        transforms: &[FTransform],
    ) -> Result<(), String> {
        if self.current == Some((pose, selected)) {
            return Ok(());
        }
        self.skin
            .skin_vertices(transforms)
            .map_err(|e| format!("Deform preview: {e}"))?;
        let mut vertices = Vec::with_capacity(self.skin.vertices().len());
        for (i, v) in self.skin.vertices().iter().enumerate() {
            let [x, y, z, _] = v.tangent_z;
            let mut color = [x, y, z].map(|n| n * 0.5 + 0.5);
            if selected != 0 {
                let w = self
                    .skin
                    .bone_weight(i, selected)
                    .ok_or_else(|| format!("Missing preview vertex {i}"))?;
                color = [w, 1. - (2. * w - 1.).abs(), 1. - w];
            }
            let [r, g, b] = color.map(|n| (n.clamp(0., 1.) * 255.).round() as u8);
            vertices.push(FSimpleElementVertex {
                position: v.position,
                color: [r, g, b, 255],
                uv: v.uv,
                id: [0; 4],
            });
        }
        self.vertices = vertices.into();
        self.current = Some((pose, selected));
        Ok(())
    }

    /// Build a window-space draw from the current mesh pose and Persona camera.
    pub fn request(
        &mut self,
        viewport: &persona::FAnimationViewportClient,
        rect: Rect,
        pose: usize,
        selected: usize,
        transforms: &[FTransform],
    ) -> Result<FRHIMeshPreview, String> {
        self.refresh(pose, selected, transforms)
            .map_err(|e| format!("Mesh vertex colors: {e}"))?;
        let target = transforms
            .get(selected)
            .ok_or("Missing preview target")?
            .translation;
        let transform = viewport.mesh_projection(rect, self.center, self.radius, target);
        Ok(FRHIMeshPreview {
            rect: [rect.min.x, rect.min.y, rect.max.x, rect.max.y],
            regions: Vec::new(),
            transform,
            vertices: self.vertices.clone(),
            indices: self.indices.clone(),
        })
    }
}
