use crate::primitive_component::UPrimitiveComponent;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPrimitiveSceneProxy {
    pub cast_dynamic_shadow: bool,
    pub render_in_main_pass: bool,
    pub max_draw_distance: f32,
    pub allow_cull_distance_volume: bool,
    pub static_mobility: bool,
    pub casts_dynamic_indirect_shadow: bool,
    pub dynamic_indirect_shadow_min_visibility: f32,
    pub distance_field_self_shadow_bias: Option<f32>,
    pub cast_static_shadow: bool,
    pub cast_contact_shadow: bool,
    pub cast_shadow_as_two_sided: bool,
    pub cast_far_shadow: bool,
    pub self_shadow_only: bool,
    pub cast_inset_shadow: bool,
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
    pub receives_decals: bool,
    pub render_custom_depth: bool,
    pub custom_depth_stencil_value: u8,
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
        let first_person = source.first_person_primitive_type
            == crate::primitive_component::EFirstPersonPrimitiveType::FirstPerson;
        Self {
            cast_dynamic_shadow: source.cast_shadow
                && source.cast_dynamic_shadow
                && !source.shadow_indirect_only
                && !first_person,
            render_in_main_pass: source.render_in_main_pass,
            max_draw_distance: if source.cached_max_draw_distance > 0. {
                source.cached_max_draw_distance
            } else {
                f32::MAX
            },
            allow_cull_distance_volume: source.allow_cull_distance_volume,
            static_mobility: source.mobility == crate::scene_component::EComponentMobility::Static,
            casts_dynamic_indirect_shadow: source.cast_dynamic_shadow
                && source.cast_shadow
                && source.cast_distance_field_indirect_shadow
                && source.mobility != crate::scene_component::EComponentMobility::Static
                && !first_person,
            dynamic_indirect_shadow_min_visibility: source
                .distance_field_indirect_shadow_min_visibility
                .clamp(0., 1.),
            distance_field_self_shadow_bias: source
                .override_distance_field_self_shadow_bias
                .then_some(source.distance_field_self_shadow_bias.max(0.)),
            cast_static_shadow: source.cast_shadow && source.cast_static_shadow && !first_person,
            cast_contact_shadow: source.cast_shadow && source.cast_contact_shadow,
            cast_shadow_as_two_sided: source.cast_shadow_as_two_sided,
            cast_far_shadow: source.cast_far_shadow && !first_person,
            self_shadow_only: source.self_shadow_only,
            cast_inset_shadow: source.self_shadow_only || source.cast_inset_shadow,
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
            cast_hidden_shadow: source.cast_shadow && source.cast_hidden_shadow && !world_space,
            reverse_culling: source.reverse_culling,
            receives_decals: source.receives_decals,
            render_custom_depth: source.render_custom_depth,
            custom_depth_stencil_value: source.custom_depth_stencil_value,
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
    /// Return the stencil write value when CustomDepth rendering is enabled.
    pub fn custom_depth_stencil(&self) -> Option<u8> {
        self.render_custom_depth
            .then_some(self.custom_depth_stencil_value)
    }

    /// Share scene registration criteria across static and instanced mesh proxies.
    pub fn needs_distance_field_scene_data(&self, track_all: bool) -> bool {
        (track_all || self.casts_dynamic_indirect_shadow)
            && self.affect_distance_field_lighting
            && (self.draw_in_game
                || self.cast_hidden_shadow
                || self.affect_indirect_lighting_while_hidden)
            && (self.cast_dynamic_shadow || self.affect_dynamic_indirect_lighting)
    }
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
