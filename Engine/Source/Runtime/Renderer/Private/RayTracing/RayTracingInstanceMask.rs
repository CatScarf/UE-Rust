use std::sync::Arc;
use ue_engine::{mesh::FStaticMeshBatch, primitive_scene_proxy::FPrimitiveSceneProxy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FSceneProxyRayTracingMaskInfo {
    pub visible_to_camera: bool,
    pub visible_to_shadow: bool,
    pub visible_to_indirect: bool,
    pub visible_to_reflections: bool,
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
            visible_to_shadow: drawn || proxy.cast_hidden_shadow,
            visible_to_indirect: indirect,
            visible_to_reflections: indirect && proxy.visible_in_reflections,
        }
    }
}

impl FSceneProxyRayTracingMaskInfo {
    /// Store the three opaque Lumen query masks in the unused triangle address bits.
    fn query_mask(self) -> u8 {
        u8::from(self.visible_to_shadow)
            | (u8::from(self.visible_to_indirect) << 1)
            | (u8::from(self.visible_to_reflections) << 2)
    }
}

/// Recover instance-wide culling flags before flattening multiple proxies into a shared BLAS.
pub(super) fn instance_masks(
    batch: FStaticMeshBatch<'_>,
    override_material: bool,
    culling: &crate::ray_tracing_instance_culling::FRayTracingCullingParameters,
) -> Arc<[u8]> {
    let mesh = batch.mesh;
    let mut masks: Vec<_> = mesh
        .mesh_card_proxies()
        .zip(mesh.mesh_card_bounds())
        .map(|((proxy, _), (bounds, transform))| {
            let world = bounds.transform_by(transform).scaled(proxy.bounds_scale);
            if !mesh.is_displaced() && culling.should_cull_instance(proxy, &world) {
                return 0;
            }
            if proxy.visible_in_ray_tracing || proxy.ray_tracing_far_field {
                FSceneProxyRayTracingMaskInfo::from(proxy).query_mask()
            } else {
                0
            }
        })
        .collect();
    if !masks.is_empty() {
        for section in mesh.batches(override_material) {
            if section.is_volume() || section.resource().is_none_or(|m| !m.two_sided) {
                continue;
            }
            section.visit_card_instances(|index| masks[index] |= 8);
        }
    }
    masks.into()
}
