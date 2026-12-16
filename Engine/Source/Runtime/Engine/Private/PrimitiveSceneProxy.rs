use crate::primitive_component::UPrimitiveComponent;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPrimitiveSceneProxy {
    pub bounds_scale: f32,
    pub min_draw_distance: f32,
    pub often_moving: bool,
    pub draw_in_game: bool,
    pub visible_in_ray_tracing: bool,
    pub instanced: bool,
    pub evaluate_world_position_offset: bool,
    pub evaluate_world_position_offset_in_ray_tracing: bool,
    pub visible_in_reflections: bool,
    pub cast_hidden_shadow: bool,
    pub reverse_culling: bool,
    pub first_person_world_space_representation: bool,
    pub emissive_light_source: bool,
    pub affect_dynamic_indirect_lighting: bool,
    pub affect_indirect_lighting_while_hidden: bool,
    pub affect_distance_field_lighting: bool,
    pub ray_tracing_far_field: bool,
    pub lighting_channel_mask: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FLumenPrimitiveTracing {
    pub hardware_ray_tracing: bool,
    pub ray_tracing_allowed: bool,
    pub has_ray_tracing_representation: bool,
    pub far_field: bool,
    pub far_field_occlusion_only: bool,
    pub distance_fields: bool,
    pub supports_distance_field: bool,
    pub supports_heightfield: bool,
}

impl From<UPrimitiveComponent> for FPrimitiveSceneProxy {
    /// Snapshot flags before a component can change on the game thread.
    fn from(source: UPrimitiveComponent) -> Self {
        let world_space = source.first_person_primitive_type
            == crate::primitive_component::EFirstPersonPrimitiveType::WorldSpaceRepresentation;
        Self {
            bounds_scale: source.bounds_scale,
            min_draw_distance: source.min_draw_distance,
            often_moving: source.mobility == crate::scene_component::EComponentMobility::Movable,
            draw_in_game: source.visible && !source.hidden_in_game,
            visible_in_ray_tracing: source.visible_in_ray_tracing,
            instanced: false,
            evaluate_world_position_offset: source.evaluate_world_position_offset,
            evaluate_world_position_offset_in_ray_tracing: source
                .evaluate_world_position_offset_in_ray_tracing,
            visible_in_reflections: source.visible_in_reflections,
            cast_hidden_shadow: source.cast_hidden_shadow && !world_space,
            reverse_culling: source.reverse_culling,
            first_person_world_space_representation: world_space,
            emissive_light_source: source.emissive_light_source,
            affect_dynamic_indirect_lighting: source.affect_dynamic_indirect_lighting,
            affect_indirect_lighting_while_hidden: source.affect_dynamic_indirect_lighting
                && source.affect_indirect_lighting_while_hidden,
            affect_distance_field_lighting: source.affect_distance_field_lighting,
            ray_tracing_far_field: source.ray_tracing_far_field,
            lighting_channel_mask: source.lighting_channels.mask(),
        }
    }
}

impl FPrimitiveSceneProxy {
    /// Evaluate Lumen scene membership for the selected trace representation.
    pub fn visible_in_lumen_scene(&self, tracing: FLumenPrimitiveTracing) -> bool {
        let mut affects = self.affect_dynamic_indirect_lighting;
        let visible = self.draw_in_game || self.affect_indirect_lighting_while_hidden;
        let traceable = if tracing.hardware_ray_tracing {
            if !tracing.ray_tracing_allowed || !tracing.has_ray_tracing_representation {
                return false;
            }
            if self.ray_tracing_far_field && tracing.far_field_occlusion_only {
                affects = false;
            }
            (self.visible_in_ray_tracing && visible)
                || (self.ray_tracing_far_field && tracing.far_field)
        } else {
            tracing.distance_fields
                && self.affect_distance_field_lighting
                && (tracing.supports_distance_field || tracing.supports_heightfield)
                && visible
        };
        affects && traceable
    }
}
