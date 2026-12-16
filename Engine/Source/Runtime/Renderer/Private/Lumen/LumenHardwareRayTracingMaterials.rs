use ue_engine::material_compiler::EBlendMode;

/// Transfer the renderer quality selection to the immutable frame without resolving backend features.
pub fn traversal_settings(
    settings: ue_engine::scalability::FLumenHardwareRayTracingSettings,
) -> rhi::FRHILumenRayTracingSettings {
    use rhi::ERHIAvoidSelfIntersectionsMode as RhiMode;
    use ue_engine::scalability::EAvoidSelfIntersectionsMode as Mode;
    rhi::FRHILumenRayTracingSettings {
        mode: match settings.avoid_self_intersections {
            Mode::Disabled => RhiMode::Disabled,
            Mode::Retrace => RhiMode::Retrace,
            Mode::AnyHit => RhiMode::AnyHit,
            Mode::Automatic => RhiMode::Automatic,
        },
        max_iterations: settings.max_iterations,
        mesh_section_visibility_test: settings.mesh_section_visibility_test,
        force_two_sided_shadows: settings.force_two_sided_shadows,
        direct_shadow_bias: settings.direct_shadow_bias(),
        skip_distances: settings.skip_distances(),
        min_sample_distance: settings.min_sample_distance(),
        surface_cache_depth_bias: settings.surface_cache_depth_bias(),
        screen_probe_bias: settings.screen_probe_bias(),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(transparent)]
pub struct FHitGroupRootConstants(u32);

impl FHitGroupRootConstants {
    const MATERIAL_MASK: u32 = (1 << 27) - 1;

    /// Pack the material lookup and section visibility flags for a minimal ray payload.
    pub fn from_section(
        index: usize,
        blend: EBlendMode,
        two_sided: bool,
        cast_shadow: bool,
        dynamic: bool,
    ) -> Result<Self, String> {
        let material =
            u32::try_from(index).map_err(|e| format!("Encode shader slot {index}: {e}"))?;
        if material > Self::MATERIAL_MASK {
            return Err(format!("Lumen shader slot {material} exceeds 27 bits"));
        }
        let cast_shadow = cast_shadow && !matches!(blend, EBlendMode::Additive);
        let masked = matches!(blend, EBlendMode::Masked { .. });
        let translucent = !matches!(blend, EBlendMode::Opaque | EBlendMode::Masked { .. });
        Ok(Self(
            material
                | (u32::from(dynamic) << 27)
                | (u32::from(masked) << 28)
                | (u32::from(cast_shadow) << 29)
                | (u32::from(two_sided) << 30)
                | (u32::from(translucent) << 31),
        ))
    }

    /// Transfer the root word without coupling the hardware backend to the material model.
    pub fn user_data(self) -> u32 {
        self.0
    }
}
