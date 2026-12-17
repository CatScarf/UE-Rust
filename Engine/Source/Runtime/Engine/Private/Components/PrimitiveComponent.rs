use crate::engine_types::FLightingChannels;
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EFirstPersonPrimitiveType {
    #[default]
    None,
    FirstPerson,
    WorldSpaceRepresentation,
}

impl EFirstPersonPrimitiveType {
    /// Decode enum names from editor packages and ordinals from byte properties.
    fn read(tag: &FPropertyTag<'_>, package: &FPackage) -> Result<Self, String> {
        match tag.data {
            [0] => return Ok(Self::None),
            [1] => return Ok(Self::FirstPerson),
            [2] => return Ok(Self::WorldSpaceRepresentation),
            data if data.len() == 8 => {}
            data => return Err(format!("Invalid first person enum payload {data:?}")),
        }
        let name = package
            .names
            .resolve(&mut ue_core::archive::FArchive::new(tag.data))
            .map_err(|e| format!("Resolve first person type: {e}"))?;
        match name.rsplit("::").next() {
            Some("FirstPerson") => Ok(Self::FirstPerson),
            Some("WorldSpaceRepresentation") => Ok(Self::WorldSpaceRepresentation),
            Some("None") => Ok(Self::None),
            _ => Err(format!("Unknown first person primitive type {name}")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UPrimitiveComponent {
    pub overrides: FPrimitiveComponentOverrides,
    pub cast_shadow: bool,
    pub cast_dynamic_shadow: bool,
    pub render_in_main_pass: bool,
    pub cast_distance_field_indirect_shadow: bool,
    pub override_distance_field_self_shadow_bias: bool,
    pub distance_field_self_shadow_bias: f32,
    pub distance_field_indirect_shadow_min_visibility: f32,
    pub cached_max_draw_distance: f32,
    pub ld_max_draw_distance: f32,
    pub allow_cull_distance_volume: bool,
    pub cast_static_shadow: bool,
    pub cast_contact_shadow: bool,
    pub cast_far_shadow: bool,
    pub cast_shadow_as_two_sided: bool,
    pub self_shadow_only: bool,
    pub cast_inset_shadow: bool,
    pub shadow_indirect_only: bool,
    pub bounds_scale: f32,
    pub min_draw_distance: f32,
    pub mobility: crate::scene_component::EComponentMobility,
    pub visible: bool,
    pub hidden_in_game: bool,
    pub visible_in_ray_tracing: bool,
    pub evaluate_world_position_offset: bool,
    pub evaluate_world_position_offset_in_ray_tracing: bool,
    pub visible_in_reflections: bool,
    pub cast_hidden_shadow: bool,
    pub emissive_light_source: bool,
    pub affect_dynamic_indirect_lighting: bool,
    pub affect_indirect_lighting_while_hidden: bool,
    pub affect_distance_field_lighting: bool,
    pub ray_tracing_far_field: bool,
    pub reverse_culling: bool,
    pub receives_decals: bool,
    pub render_custom_depth: bool,
    pub custom_depth_stencil_value: u8,
    pub first_person_primitive_type: EFirstPersonPrimitiveType,
    pub lighting_channels: FLightingChannels,
}

impl Default for UPrimitiveComponent {
    /// Initialize primitive lighting flags before applying archetype and instance fields.
    fn default() -> Self {
        Self {
            overrides: Default::default(),
            cast_shadow: false,
            cast_dynamic_shadow: true,
            render_in_main_pass: true,
            cast_distance_field_indirect_shadow: false,
            override_distance_field_self_shadow_bias: false,
            distance_field_self_shadow_bias: 0.,
            distance_field_indirect_shadow_min_visibility: 0.,
            cached_max_draw_distance: 0.,
            ld_max_draw_distance: 0.,
            allow_cull_distance_volume: true,
            cast_static_shadow: true,
            cast_contact_shadow: true,
            cast_far_shadow: false,
            cast_shadow_as_two_sided: false,
            self_shadow_only: false,
            cast_inset_shadow: false,
            shadow_indirect_only: false,
            bounds_scale: 1.,
            min_draw_distance: 0.,
            mobility: crate::scene_component::EComponentMobility::Static,
            visible: true,
            hidden_in_game: false,
            visible_in_ray_tracing: true,
            evaluate_world_position_offset: true,
            evaluate_world_position_offset_in_ray_tracing: false,
            visible_in_reflections: true,
            cast_hidden_shadow: false,
            emissive_light_source: false,
            affect_dynamic_indirect_lighting: true,
            affect_indirect_lighting_while_hidden: false,
            affect_distance_field_lighting: true,
            ray_tracing_far_field: false,
            reverse_culling: false,
            receives_decals: true,
            render_custom_depth: false,
            custom_depth_stencil_value: 0,
            first_person_primitive_type: Default::default(),
            lighting_channels: Default::default(),
        }
    }
}

/// Record explicit fields independently from their values, including explicit native defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FPrimitiveComponentOverrides(u64);

#[derive(Clone, Copy)]
enum EPrimitiveField {
    Visible,
    HiddenInGame,
    VisibleInRayTracing,
    EvaluateWorldPositionOffset,
    EvaluateWorldPositionOffsetInRayTracing,
    VisibleInReflections,
    CastHiddenShadow,
    EmissiveLightSource,
    AffectDynamicIndirectLighting,
    AffectIndirectLightingWhileHidden,
    AffectDistanceFieldLighting,
    RayTracingFarField,
    ReverseCulling,
    ReceivesDecals,
    RenderCustomDepth,
    CustomDepthStencilValue,
    CastShadow,
    CastDynamicShadow,
    RenderInMainPass,
    CastStaticShadow,
    CastContactShadow,
    CastFarShadow,
    CastShadowAsTwoSided,
    SelfShadowOnly,
    CastInsetShadow,
    ShadowIndirectOnly,
    CastDistanceFieldIndirectShadow,
    OverrideDistanceFieldSelfShadowBias,
    DistanceFieldSelfShadowBias,
    DistanceFieldIndirectShadowMinVisibility,
    CachedMaxDrawDistance,
    LDMaxDrawDistance,
    AllowCullDistanceVolume,
    BoundsScale,
    MinDrawDistance,
    Mobility,
    FirstPersonPrimitiveType,
    LightingChannels,
}

const _: () = assert!((EPrimitiveField::LightingChannels as u32) < u64::BITS);

impl FPrimitiveComponentOverrides {
    /// Remember a successfully decoded field from an instance or its closest template.
    fn insert(&mut self, field: EPrimitiveField) {
        self.0 |= 1 << field as u32;
    }

    /// Select the nearest template only if a more specific layer did not supply this field.
    fn inherit<T: Copy>(&mut self, base: Self, field: EPrimitiveField, target: &mut T, value: T) {
        let bit = 1 << field as u32;
        if self.0 & bit == 0 && base.0 & bit != 0 {
            *target = value;
            self.0 |= bit;
        }
    }
}

impl UPrimitiveComponent {
    /// Apply the mesh constructor defaults before reading serialized component overrides.
    pub fn mesh_defaults() -> Self {
        Self {
            cast_shadow: true,
            ..Self::default()
        }
    }

    /// Read a mesh component even when the mesh reference itself is inherited.
    pub fn from_mesh_fields(
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mut component = Self::mesh_defaults();
        component
            .apply_fields(package, fields)
            .map_err(|e| format!("Read mesh primitive flags: {e}"))?;
        Ok(component)
    }

    /// Merge a generated class template without replacing explicit instance values.
    pub fn inherit(&mut self, base: &Self) {
        use EPrimitiveField as Field;
        macro_rules! inherit {
            ($key:ident,$member:ident) => {
                self.overrides
                    .inherit(base.overrides, Field::$key, &mut self.$member, base.$member)
            };
        }
        inherit!(Visible, visible);
        inherit!(HiddenInGame, hidden_in_game);
        inherit!(VisibleInRayTracing, visible_in_ray_tracing);
        inherit!(EvaluateWorldPositionOffset, evaluate_world_position_offset);
        inherit!(
            EvaluateWorldPositionOffsetInRayTracing,
            evaluate_world_position_offset_in_ray_tracing
        );
        inherit!(VisibleInReflections, visible_in_reflections);
        inherit!(CastHiddenShadow, cast_hidden_shadow);
        inherit!(EmissiveLightSource, emissive_light_source);
        inherit!(
            AffectDynamicIndirectLighting,
            affect_dynamic_indirect_lighting
        );
        inherit!(
            AffectIndirectLightingWhileHidden,
            affect_indirect_lighting_while_hidden
        );
        inherit!(AffectDistanceFieldLighting, affect_distance_field_lighting);
        inherit!(RayTracingFarField, ray_tracing_far_field);
        inherit!(ReverseCulling, reverse_culling);
        inherit!(ReceivesDecals, receives_decals);
        inherit!(RenderCustomDepth, render_custom_depth);
        inherit!(CustomDepthStencilValue, custom_depth_stencil_value);
        inherit!(CastShadow, cast_shadow);
        inherit!(CastDynamicShadow, cast_dynamic_shadow);
        inherit!(RenderInMainPass, render_in_main_pass);
        inherit!(CastStaticShadow, cast_static_shadow);
        inherit!(CastContactShadow, cast_contact_shadow);
        inherit!(CastFarShadow, cast_far_shadow);
        inherit!(CastShadowAsTwoSided, cast_shadow_as_two_sided);
        inherit!(SelfShadowOnly, self_shadow_only);
        inherit!(CastInsetShadow, cast_inset_shadow);
        inherit!(ShadowIndirectOnly, shadow_indirect_only);
        inherit!(
            CastDistanceFieldIndirectShadow,
            cast_distance_field_indirect_shadow
        );
        inherit!(
            OverrideDistanceFieldSelfShadowBias,
            override_distance_field_self_shadow_bias
        );
        inherit!(DistanceFieldSelfShadowBias, distance_field_self_shadow_bias);
        inherit!(
            DistanceFieldIndirectShadowMinVisibility,
            distance_field_indirect_shadow_min_visibility
        );
        inherit!(CachedMaxDrawDistance, cached_max_draw_distance);
        inherit!(LDMaxDrawDistance, ld_max_draw_distance);
        inherit!(AllowCullDistanceVolume, allow_cull_distance_volume);
        inherit!(BoundsScale, bounds_scale);
        inherit!(MinDrawDistance, min_draw_distance);
        inherit!(Mobility, mobility);
        inherit!(FirstPersonPrimitiveType, first_person_primitive_type);
        inherit!(LightingChannels, lighting_channels);
    }

    /// Resolve the indirect-only setting from its containing Lightmass property.
    fn read_lightmass(&mut self, package: &FPackage, tag: &FPropertyTag<'_>) -> Result<(), String> {
        let mut reader = ue_core::archive::FArchive::new(tag.data);
        let settings = FPropertyTag::fields(&mut reader, &package.names, package.summary.ue5)
            .map_err(|e| format!("Read LightmassSettings fields: {e}"))?;
        for property in settings {
            if property.name == "bShadowIndirectOnly" {
                self.apply_flag(&property)
                    .map_err(|e| format!("Decode indirect shadow setting: {e}"))?;
            }
        }
        Ok(())
    }

    /// Decode a tagged flag and retain whether it was explicitly serialized.
    pub fn apply_flag(&mut self, tag: &FPropertyTag<'_>) -> Result<(), String> {
        use EPrimitiveField as Field;
        let (field, target) = match tag.name.as_str() {
            "bVisible" => (Field::Visible, &mut self.visible),
            "bReceivesDecals" => (Field::ReceivesDecals, &mut self.receives_decals),
            "bHiddenInGame" => (Field::HiddenInGame, &mut self.hidden_in_game),
            "bVisibleInRayTracing" => {
                (Field::VisibleInRayTracing, &mut self.visible_in_ray_tracing)
            }
            "bEvaluateWorldPositionOffset" => (
                Field::EvaluateWorldPositionOffset,
                &mut self.evaluate_world_position_offset,
            ),
            "bEvaluateWorldPositionOffsetInRayTracing" => (
                Field::EvaluateWorldPositionOffsetInRayTracing,
                &mut self.evaluate_world_position_offset_in_ray_tracing,
            ),
            "bVisibleInReflections" => (
                Field::VisibleInReflections,
                &mut self.visible_in_reflections,
            ),
            "bCastHiddenShadow" => (Field::CastHiddenShadow, &mut self.cast_hidden_shadow),
            "bEmissiveLightSource" => (Field::EmissiveLightSource, &mut self.emissive_light_source),
            "bAffectDynamicIndirectLighting" => (
                Field::AffectDynamicIndirectLighting,
                &mut self.affect_dynamic_indirect_lighting,
            ),
            "bAffectIndirectLightingWhileHidden" => (
                Field::AffectIndirectLightingWhileHidden,
                &mut self.affect_indirect_lighting_while_hidden,
            ),
            "bAffectDistanceFieldLighting" => (
                Field::AffectDistanceFieldLighting,
                &mut self.affect_distance_field_lighting,
            ),
            "bRayTracingFarField" => (Field::RayTracingFarField, &mut self.ray_tracing_far_field),
            "bReverseCulling" => (Field::ReverseCulling, &mut self.reverse_culling),
            "bRenderCustomDepth" => (Field::RenderCustomDepth, &mut self.render_custom_depth),
            "CastShadow" => (Field::CastShadow, &mut self.cast_shadow),
            "bCastDynamicShadow" => (Field::CastDynamicShadow, &mut self.cast_dynamic_shadow),
            "bRenderInMainPass" => (Field::RenderInMainPass, &mut self.render_in_main_pass),
            "bCastStaticShadow" => (Field::CastStaticShadow, &mut self.cast_static_shadow),
            "bCastContactShadow" => (Field::CastContactShadow, &mut self.cast_contact_shadow),
            "bCastFarShadow" => (Field::CastFarShadow, &mut self.cast_far_shadow),
            "bCastShadowAsTwoSided" => (
                Field::CastShadowAsTwoSided,
                &mut self.cast_shadow_as_two_sided,
            ),
            "bSelfShadowOnly" => (Field::SelfShadowOnly, &mut self.self_shadow_only),
            "bCastInsetShadow" => (Field::CastInsetShadow, &mut self.cast_inset_shadow),
            "bShadowIndirectOnly" => (Field::ShadowIndirectOnly, &mut self.shadow_indirect_only),
            "bCastDistanceFieldIndirectShadow" => (
                Field::CastDistanceFieldIndirectShadow,
                &mut self.cast_distance_field_indirect_shadow,
            ),
            "bOverrideDistanceFieldSelfShadowBias" => (
                Field::OverrideDistanceFieldSelfShadowBias,
                &mut self.override_distance_field_self_shadow_bias,
            ),
            "bAllowCullDistanceVolume" => (
                Field::AllowCullDistanceVolume,
                &mut self.allow_cull_distance_volume,
            ),
            _ => return Ok(()),
        };
        if tag.types.first().map(String::as_str) != Some("BoolProperty") {
            return Err(format!(
                "Expected primitive flag {} to be boolean, got {:?}",
                tag.name, tag.types
            ));
        }
        *target = tag.flags & 16 != 0;
        self.overrides.insert(field);
        Ok(())
    }

    /// Read render participation independently of collision and shadow casting.
    pub fn from_fields(package: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut primitive = Self::default();
        primitive
            .apply_fields(package, fields)
            .map_err(|e| format!("Read primitive lighting: {e}"))?;
        Ok(primitive)
    }

    /// Keep inherited values for tags omitted by a component instance.
    pub fn apply_fields(
        &mut self,
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
    ) -> Result<(), String> {
        for tag in fields {
            match tag.name.as_str() {
                "Mobility" => {
                    self.mobility = crate::scene_component::EComponentMobility::from_property(
                        package,
                        tag,
                        "primitive",
                    )
                    .map_err(|e| format!("Apply primitive mobility: {e}"))?;
                    self.overrides.insert(EPrimitiveField::Mobility);
                }
                "MinDrawDistance"
                | "BoundsScale"
                | "CachedMaxDrawDistance"
                | "LDMaxDrawDistance"
                | "DistanceFieldSelfShadowBias"
                | "DistanceFieldIndirectShadowMinVisibility" => {
                    let value = f32::from_le_bytes(
                        tag.data
                            .try_into()
                            .map_err(|e| format!("Read primitive {}: {e}", tag.name))?,
                    );
                    if !value.is_finite() {
                        return Err(format!("Invalid {} on primitive", tag.name));
                    }
                    use EPrimitiveField as Field;
                    let (field, target) = match tag.name.as_str() {
                        "MinDrawDistance" => (Field::MinDrawDistance, &mut self.min_draw_distance),
                        "CachedMaxDrawDistance" => (
                            Field::CachedMaxDrawDistance,
                            &mut self.cached_max_draw_distance,
                        ),
                        "LDMaxDrawDistance" => {
                            (Field::LDMaxDrawDistance, &mut self.ld_max_draw_distance)
                        }
                        "DistanceFieldSelfShadowBias" => (
                            Field::DistanceFieldSelfShadowBias,
                            &mut self.distance_field_self_shadow_bias,
                        ),
                        "DistanceFieldIndirectShadowMinVisibility" => (
                            Field::DistanceFieldIndirectShadowMinVisibility,
                            &mut self.distance_field_indirect_shadow_min_visibility,
                        ),
                        _ => (Field::BoundsScale, &mut self.bounds_scale),
                    };
                    *target = value;
                    self.overrides.insert(field);
                }
                "LightmassSettings" => self
                    .read_lightmass(package, tag)
                    .map_err(|e| format!("Apply mesh lighting settings: {e}"))?,
                "CustomDepthStencilValue" => {
                    let value = if tag.data.len() == 1 {
                        i32::from(tag.data[0])
                    } else {
                        ue_core::archive::FArchive::new(tag.data)
                            .i32("CustomDepthStencilValue")
                            .map_err(|e| format!("Read primitive custom stencil: {e}"))?
                    };
                    self.custom_depth_stencil_value = value.clamp(0, 255) as u8;
                    self.overrides
                        .insert(EPrimitiveField::CustomDepthStencilValue);
                }
                "FirstPersonPrimitiveType" => {
                    self.first_person_primitive_type =
                        EFirstPersonPrimitiveType::read(tag, package)
                            .map_err(|e| format!("Read primitive view role: {e}"))?;
                    self.overrides
                        .insert(EPrimitiveField::FirstPersonPrimitiveType);
                }
                "LightingChannels" => {
                    self.lighting_channels
                        .apply(package, tag)
                        .map_err(|e| format!("Decode primitive lighting channels: {e}"))?;
                    self.overrides.insert(EPrimitiveField::LightingChannels);
                }
                _ => self
                    .apply_flag(tag)
                    .map_err(|e| format!("Apply primitive {}: {e}", tag.name))?,
            }
        }
        Ok(())
    }
}

impl UPrimitiveComponent {
    /// Return the stencil write value when CustomDepth rendering is enabled.
    pub fn custom_depth_stencil(&self) -> Option<u8> {
        self.render_custom_depth
            .then_some(self.custom_depth_stencil_value)
    }
}
