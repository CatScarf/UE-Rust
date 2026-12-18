use std::sync::Arc;
use ue_engine::{mesh::FStaticMeshBatch, primitive_scene_proxy::FPrimitiveSceneProxy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FSceneProxyRayTracingMaskInfo {
    pub visible_to_camera: bool,
    pub visible_to_shadow: bool,
    pub visible_to_indirect: bool,
    pub visible_to_reflections: bool,
    pub first_person_world_space_representation: bool,
}

impl From<FPrimitiveSceneProxy> for FSceneProxyRayTracingMaskInfo {
    /// Resolve proxy visibility before restricting individual material segments.
    fn from(proxy: FPrimitiveSceneProxy) -> Self {
        let drawn = proxy.ray_tracing_far_field || proxy.draw_in_game;
        let indirect = proxy.ray_tracing_far_field
            || if drawn {
                proxy.affect_dynamic_indirect_lighting
            } else {
                proxy.affect_indirect_lighting_while_hidden
            };
        Self {
            visible_to_camera: drawn,
            visible_to_shadow: proxy.cast_dynamic_shadow && (drawn || proxy.cast_hidden_shadow),
            visible_to_indirect: indirect,
            visible_to_reflections: indirect && proxy.visible_in_reflections,
            first_person_world_space_representation: proxy.first_person_world_space_representation,
        }
    }
}

impl FSceneProxyRayTracingMaskInfo {
    /// Preserve the native visibility categories before processing material sections.
    pub fn query_mask(self) -> rhi::FRayTracingInstanceMaskAndFlags {
        let mut result = rhi::FRayTracingInstanceMaskAndFlags::new(
            self.visible_to_camera,
            self.visible_to_shadow,
            self.visible_to_indirect,
            self.visible_to_reflections,
        );
        result.first_person_world_space = self.first_person_world_space_representation;
        result
    }
}

/// Convert a component pose to the three affine rows consumed by a TLAS instance.
fn local_instance(
    first_face: usize,
    buffers: &ue_engine::mesh::FPositionVertexBuffer,
    pose: ue_core::transform::FTransform,
) -> rhi::FRayTracingGeometryInstance<'_> {
    let axes: [[f64; 3]; 3] = std::array::from_fn(|axis| {
        let mut v = [0.; 3];
        v[axis] = pose.scale[axis];
        pose.rotation.rotate(v)
    });
    let transform = std::array::from_fn(|row| {
        [
            axes[0][row],
            axes[1][row],
            axes[2][row],
            pose.translation[row],
        ]
    });
    rhi::FRayTracingGeometryInstance {
        first_face,
        positions: &buffers.positions,
        indices: &buffers.indices,
        transform,
    }
}

/// Resolve the shared instance list once per primitive, independent of its material count.
pub(super) fn geometry_instances(
    batch: FStaticMeshBatch<'_>,
) -> Option<Arc<[rhi::FRayTracingGeometryInstance<'_>]>> {
    let instances = batch.mesh.ray_tracing_instances()?;
    Some(
        instances
            .map(|(face, buffers, pose)| local_instance(face, buffers, pose))
            .collect(),
    )
}

/// Build a standalone text instance without allocating a surface-cache card for its font page.
pub(super) fn text_instance(
    batch: FStaticMeshBatch<'_>,
) -> Option<(
    rhi::FRayTracingInstanceMaskAndFlags,
    rhi::FRayTracingGeometryInstance<'_>,
)> {
    let (first, buffers, pose) = batch.text_ray_geometry()?;
    let (proxy, _) = batch.ray_tracing_bounds()?;
    let mut mask = FSceneProxyRayTracingMaskInfo::from(proxy).query_mask();
    if let Some(material) = batch.resource() {
        mask.disable_triangle_culling = material.two_sided;
        mask.dynamic_geometry = material
            .program
            .as_ref()
            .is_some_and(|p| p.vertex_shader.is_some());
    }
    mask.reverse_culling = proxy.reverse_culling
        ^ (mask.dynamic_geometry && pose.scale.into_iter().product::<f64>() < 0.);
    Some((mask, local_instance(first, buffers, pose)))
}

/// Aggregate flags across all material sections before choosing one representation per instance.
pub(super) fn instance_masks(
    batch: FStaticMeshBatch<'_>,
    override_material: bool,
    culling: &crate::ray_tracing_instance_culling::FRayTracingCullingParameters,
    settings: ue_engine::scalability::FLumenHardwareRayTracingSettings,
    origin: [f64; 3],
) -> Arc<[rhi::FRayTracingInstanceMaskAndFlags]> {
    use ue_engine::ray_tracing_wpo;
    let mesh = batch.mesh;
    let mut sections = vec![(false, false); mesh.mesh_card_proxies().len()];
    if sections.is_empty() {
        return Arc::from([]);
    }
    for section in mesh.batches(override_material) {
        if section.is_volume() {
            continue;
        }
        let Some(material) = section.resource() else {
            continue;
        };
        let wpo = material
            .program
            .as_ref()
            .is_some_and(|program| program.vertex_shader.is_some());
        if !material.two_sided && !wpo {
            continue;
        }
        section.visit_card_instances(|index| {
            sections[index].0 |= material.two_sided;
            sections[index].1 |= wpo;
        });
    }
    let mut sources = mesh
        .mesh_card_proxies()
        .zip(mesh.mesh_card_bounds())
        .zip(sections);
    let mut masks = Vec::with_capacity(sources.len());
    let movable = mesh.is_displaced() || mesh.has_component_motion();
    for (component, bounds) in mesh.ray_tracing_component_bounds() {
        for (index, (((proxy, _), (_, transform)), (two_sided, uses_wpo))) in
            component.zip(sources.by_ref())
        {
            if !(proxy.visible_in_ray_tracing || proxy.ray_tracing_far_field)
                || (!movable && culling.should_cull_instance(proxy, &bounds))
            {
                masks.push(Default::default());
                continue;
            }
            let policy = ray_tracing_wpo::resolve_ray_tracing_wpo_config(
                ray_tracing_wpo::FRayTracingWPOInputs {
                    instanced: proxy.instanced,
                    nanite_proxy_mesh: mesh.is_nanite_card_instance(index),
                    materials_use_world_position_offset: uses_wpo,
                    evaluate_world_position_offset: proxy.evaluate_world_position_offset,
                    evaluate_world_position_offset_in_ray_tracing: proxy
                        .evaluate_world_position_offset_in_ray_tracing,
                    ..Default::default()
                },
                settings,
            );
            if !policy.has_ray_tracing_representation {
                masks.push(Default::default());
                continue;
            }
            let mut mask = FSceneProxyRayTracingMaskInfo::from(proxy).query_mask();
            mask.disable_triangle_culling = two_sided;
            mask.dynamic_geometry = policy.evaluate_in_view(origin, &bounds, settings);
            // DXR evaluates local winding before applying the instance transform.
            let baked = mask.dynamic_geometry || mesh.has_component_motion();
            mask.reverse_culling = proxy.reverse_culling
                ^ (baked && transform.scale.into_iter().product::<f64>() < 0.);
            masks.push(mask);
        }
    }
    masks.into()
}

/// Evaluate animated positions in the same leaf order as the immutable material stream.
pub(super) fn dynamic_geometry(
    batch: FStaticMeshBatch<'_>,
    masks: &[rhi::FRayTracingInstanceMaskAndFlags],
    clock: [f32; 2],
    camera_origin: [f32; 3],
    view_axes: [[f32; 3]; 3],
) -> Result<Option<Arc<[ue_engine::mesh::Triangle]>>, String> {
    let Some(mut factory) = batch.dynamic_vertices(camera_origin, view_axes, clock) else {
        return Ok(None);
    };
    if !masks.is_empty() && !masks.iter().any(|mask| mask.dynamic_geometry) {
        return Ok(None);
    }
    let shape = batch.mesh;
    let triangles = batch
        .ray_tracing_face_order()
        .iter()
        .map(|&face| {
            factory
                .triangle(
                    shape.faces()[face],
                    shape.normals().get(face).copied(),
                    shape.tangents().get(face).copied(),
                    shape.vertex_uvs(face),
                    Some(shape.vertex_colors(face)),
                )
                .map_err(|e| format!("Displace ray tracing face {face}: {e}"))
        })
        .collect::<Result<Arc<[_]>, _>>()
        .map_err(|e| format!("Evaluate dynamic ray geometry: {e}"))?;
    Ok(Some(triangles))
}
