use rhi::{FRHIMeshPreview, FSimpleElementVertex};
use slate_core::Rect;
use std::sync::Arc;
use ue_core::transform::FTransform;
use ue_engine::{
    skeletal_mesh_model::FSkeletalMeshModel, skinned_mesh_cpu_skinning::FSkinnedMeshObjectCPUSkin,
};

struct FPreviewLinkup {
    reference: ue_engine::reference_skeleton::FReferenceSkeleton,
    links: ue_engine::bone_pose::FSkeletonToMeshLinkup,
    local: Vec<FTransform>,
    component: Vec<FTransform>,
}

impl FPreviewLinkup {
    /// Map the current skeleton frame into reusable mesh pose storage.
    fn sample(&mut self, source: &[FTransform]) -> Result<(), String> {
        ue_engine::bone_pose::FCSPose::evaluate_into(
            &self.reference,
            &mut self.local,
            &mut self.component,
            |pose| {
                self.links
                    .transfer_components(source, pose)
                    .map_err(|e| format!("Sample mesh linkup: {e}"))
            },
        )
        .map_err(|e| format!("Mesh pose storage: {e}"))
    }
}

pub(super) struct FSkeletalMeshPreview {
    linkup: Option<FPreviewLinkup>,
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
            linkup: None,
            indices: indices.into(),
            vertices: Arc::default(),
            current: None,
            center: model.mesh.origin,
            radius: model.mesh.radius,
            enabled: true,
        })
    }

    /// Keep the mesh and skeleton index spaces separate during animation playback.
    pub fn linked(
        mut model: FSkeletalMeshModel,
        skeleton: &ue_engine::skeleton::USkeleton,
    ) -> Result<Self, String> {
        model
            .mesh
            .bind(skeleton)
            .map_err(|e| format!("Bind preview skeleton: {e}"))?;
        let mut result = Self::new(&model).map_err(|e| format!("Build skin: {e}"))?;
        let reference = model.mesh.reference_skeleton;
        let links = ue_engine::bone_pose::FSkeletonToMeshLinkup::build(
            &skeleton.reference_skeleton,
            &reference,
        )
        .map_err(|e| format!("Preview linkup: {e}"))?;
        let local = reference.ref_bone_pose().to_vec();
        result.linkup = Some(FPreviewLinkup {
            reference,
            links,
            component: local.clone(),
            local,
        });
        Ok(result)
    }

    /// Discard the pose key while keeping the previous frame alive until its draw completes.
    pub fn invalidate(&mut self) {
        self.current = None;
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
        let (transforms, weight_bone) = if let Some(link) = &mut self.linkup {
            link.sample(transforms)
                .map_err(|e| format!("Apply animated pose: {e}"))?;
            (link.component.as_slice(), link.links.mesh_index(selected))
        } else {
            (transforms, Some(selected))
        };
        self.skin
            .skin_vertices(transforms)
            .map_err(|e| format!("Deform preview: {e}"))?;
        let mut vertices = Vec::with_capacity(self.skin.vertices().len());
        for (i, v) in self.skin.vertices().iter().enumerate() {
            let [x, y, z, _] = v.tangent_z;
            let mut color = [x, y, z].map(|n| n * 0.5 + 0.5);
            if let Some(bone) = weight_bone.filter(|&i| i != 0) {
                let w = self
                    .skin
                    .bone_weight(i, bone)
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
            sections: Default::default(),
            scene_depth: None,
            rect: [rect.min.x, rect.min.y, rect.max.x, rect.max.y],
            regions: Vec::new(),
            transform,
            vertices: self.vertices.clone(),
            indices: self.indices.clone(),
        })
    }
}
