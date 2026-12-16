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
    pub first_person_primitive_type: EFirstPersonPrimitiveType,
    pub lighting_channels: FLightingChannels,
}

impl Default for UPrimitiveComponent {
    /// Initialize primitive lighting flags before applying archetype and instance fields.
    fn default() -> Self {
        Self {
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
            first_person_primitive_type: Default::default(),
            lighting_channels: Default::default(),
        }
    }
}

impl UPrimitiveComponent {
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
            let target = match tag.name.as_str() {
                "Mobility" => {
                    self.mobility = crate::scene_component::EComponentMobility::from_property(
                        package,
                        tag,
                        "primitive",
                    )
                    .map_err(|e| format!("Apply primitive mobility: {e}"))?;
                    continue;
                }
                "MinDrawDistance" | "BoundsScale" => {
                    let value = f32::from_le_bytes(
                        tag.data
                            .try_into()
                            .map_err(|e| format!("Read primitive {}: {e}", tag.name))?,
                    );
                    if !value.is_finite() {
                        return Err(format!("Invalid {} on primitive", tag.name));
                    }
                    if tag.name == "MinDrawDistance" {
                        self.min_draw_distance = value;
                    } else {
                        self.bounds_scale = value;
                    }
                    continue;
                }
                "bVisible" => &mut self.visible,
                "bHiddenInGame" => &mut self.hidden_in_game,
                "bVisibleInRayTracing" => &mut self.visible_in_ray_tracing,
                "bEvaluateWorldPositionOffset" => &mut self.evaluate_world_position_offset,
                "bEvaluateWorldPositionOffsetInRayTracing" => {
                    &mut self.evaluate_world_position_offset_in_ray_tracing
                }
                "bVisibleInReflections" => &mut self.visible_in_reflections,
                "bCastHiddenShadow" => &mut self.cast_hidden_shadow,
                "bEmissiveLightSource" => &mut self.emissive_light_source,
                "bAffectDynamicIndirectLighting" => &mut self.affect_dynamic_indirect_lighting,
                "bAffectIndirectLightingWhileHidden" => {
                    &mut self.affect_indirect_lighting_while_hidden
                }
                "bAffectDistanceFieldLighting" => &mut self.affect_distance_field_lighting,
                "bRayTracingFarField" => &mut self.ray_tracing_far_field,
                "bReverseCulling" => &mut self.reverse_culling,
                "FirstPersonPrimitiveType" => {
                    self.first_person_primitive_type =
                        EFirstPersonPrimitiveType::read(tag, package)
                            .map_err(|e| format!("Read primitive view role: {e}"))?;
                    continue;
                }
                "LightingChannels" => {
                    self.lighting_channels
                        .apply(package, tag)
                        .map_err(|e| format!("Decode primitive lighting channels: {e}"))?;
                    continue;
                }
                _ => continue,
            };
            if tag.types.first().map(String::as_str) != Some("BoolProperty") {
                return Err(format!(
                    "Expected primitive flag {} to be boolean, got {:?}",
                    tag.name, tag.types
                ));
            }
            *target = tag.flags & 16 != 0;
        }
        Ok(())
    }
}
