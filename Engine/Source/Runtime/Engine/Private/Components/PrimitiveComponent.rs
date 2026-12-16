use crate::engine_types::FLightingChannels;
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UPrimitiveComponent {
    pub bounds_scale: f32,
    pub min_draw_distance: f32,
    pub visible: bool,
    pub hidden_in_game: bool,
    pub visible_in_ray_tracing: bool,
    pub visible_in_reflections: bool,
    pub cast_hidden_shadow: bool,
    pub emissive_light_source: bool,
    pub affect_dynamic_indirect_lighting: bool,
    pub affect_indirect_lighting_while_hidden: bool,
    pub affect_distance_field_lighting: bool,
    pub ray_tracing_far_field: bool,
    pub lighting_channels: FLightingChannels,
}

impl Default for UPrimitiveComponent {
    /// Initialize primitive lighting flags before applying archetype and instance fields.
    fn default() -> Self {
        Self {
            bounds_scale: 1.,
            min_draw_distance: 0.,
            visible: true,
            hidden_in_game: false,
            visible_in_ray_tracing: true,
            visible_in_reflections: true,
            cast_hidden_shadow: false,
            emissive_light_source: false,
            affect_dynamic_indirect_lighting: true,
            affect_indirect_lighting_while_hidden: false,
            affect_distance_field_lighting: true,
            ray_tracing_far_field: false,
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
                "bVisibleInReflections" => &mut self.visible_in_reflections,
                "bCastHiddenShadow" => &mut self.cast_hidden_shadow,
                "bEmissiveLightSource" => &mut self.emissive_light_source,
                "bAffectDynamicIndirectLighting" => &mut self.affect_dynamic_indirect_lighting,
                "bAffectIndirectLightingWhileHidden" => {
                    &mut self.affect_indirect_lighting_while_hidden
                }
                "bAffectDistanceFieldLighting" => &mut self.affect_distance_field_lighting,
                "bRayTracingFarField" => &mut self.ray_tracing_far_field,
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
