use crate::scalability::FLumenHardwareRayTracingSettings;
use ue_core::box_sphere_bounds::FBoxSphereBounds;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRayTracingWPOInputs {
    pub has_valid_ray_tracing_geometry: bool,
    pub instanced: bool,
    pub nanite_proxy_mesh: bool,
    pub materials_use_world_position_offset: bool,
    pub evaluate_world_position_offset: bool,
    pub evaluate_world_position_offset_in_ray_tracing: bool,
    pub supports_per_instance_dynamic_geometry: bool,
}

impl Default for FRayTracingWPOInputs {
    /// Start with a valid rigid proxy and defer deformation until all participants opt in.
    fn default() -> Self {
        Self {
            has_valid_ray_tracing_geometry: true,
            instanced: false,
            nanite_proxy_mesh: false,
            materials_use_world_position_offset: false,
            evaluate_world_position_offset: false,
            evaluate_world_position_offset_in_ray_tracing: false,
            supports_per_instance_dynamic_geometry: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRayTracingWPOConfig {
    pub has_ray_tracing_representation: bool,
    pub dynamic_ray_tracing_geometry: bool,
    pub per_instance_dynamic_geometry_refused: bool,
}

/// Resolve static policy, proxy restrictions and per-instance overrides in that order.
pub fn resolve_ray_tracing_wpo_config(
    inputs: FRayTracingWPOInputs,
    settings: FLumenHardwareRayTracingSettings,
) -> FRayTracingWPOConfig {
    if !inputs.has_valid_ray_tracing_geometry {
        return FRayTracingWPOConfig::default();
    }
    if !(inputs.materials_use_world_position_offset
        && inputs.evaluate_world_position_offset
        && inputs.evaluate_world_position_offset_in_ray_tracing)
    {
        return FRayTracingWPOConfig {
            has_ray_tracing_representation: true,
            ..Default::default()
        };
    }
    let visible = settings.static_meshes_wpo != 0;
    let mut dynamic = settings.static_meshes_wpo == 1;
    if inputs.nanite_proxy_mesh && !settings.nanite_proxies_wpo {
        dynamic = false;
    }
    if inputs.instanced && settings.instances_evaluate_wpo >= 0 {
        dynamic = settings.instances_evaluate_wpo != 0;
    }
    dynamic &= visible;
    FRayTracingWPOConfig {
        has_ray_tracing_representation: visible,
        dynamic_ray_tracing_geometry: dynamic && inputs.supports_per_instance_dynamic_geometry,
        per_instance_dynamic_geometry_refused: dynamic
            && !inputs.supports_per_instance_dynamic_geometry,
    }
}

impl FRayTracingWPOConfig {
    /// Fall back to the static LOD outside the evaluation sphere without hiding the primitive.
    pub fn evaluate_in_view(
        self,
        origin: [f64; 3],
        bounds: &FBoxSphereBounds,
        settings: FLumenHardwareRayTracingSettings,
    ) -> bool {
        if !self.dynamic_ray_tracing_geometry {
            return false;
        }
        if !settings.wpo_culling {
            return true;
        }
        let [x, y, z] = std::array::from_fn(|i| origin[i] - bounds.origin[i]);
        let distance = (x * x + y * y + z * z).sqrt();
        distance <= f64::from(settings.wpo_culling_radius()) + bounds.sphere_radius
    }
}
