use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FExponentialHeightFogData {
    pub fog_density: f32,
    pub fog_height_falloff: f32,
    pub fog_height_offset: f32,
}

impl Default for FExponentialHeightFogData {
    /// Construct the standalone height distribution before applying component overrides.
    fn default() -> Self {
        Self {
            fog_density: 0.02,
            fog_height_falloff: 0.2,
            fog_height_offset: 0.,
        }
    }
}

impl FExponentialHeightFogData {
    /// Decode a tagged distribution against the owning package's name table.
    pub(crate) fn apply(
        &mut self,
        package: &FPackage,
        field: &FPropertyTag<'_>,
    ) -> Result<(), String> {
        if field.types.first().map(String::as_str) != Some("StructProperty")
            || field.types.get(1).map(String::as_str) != Some("ExponentialHeightFogData")
        {
            return Err(format!("Unexpected {} type {:?}", field.name, field.types));
        }
        let mut archive = FArchive::new(field.data);
        let tags = FPropertyTag::fields(
            &mut archive,
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read {} distribution: {e}", field.name))?;
        if archive.position != field.data.len() {
            return Err(format!("Trailing bytes in {}", field.name));
        }
        self.apply_fields(&tags)
            .map_err(|e| format!("Decode {}: {e}", field.name))
    }

    /// Preserve omitted layer defaults and allow signed vertical displacements.
    pub fn apply_fields(&mut self, tags: &[FPropertyTag<'_>]) -> Result<(), String> {
        for tag in tags {
            let dest = match tag.name.as_str() {
                "FogDensity" => &mut self.fog_density,
                "FogHeightFalloff" => &mut self.fog_height_falloff,
                "FogHeightOffset" => &mut self.fog_height_offset,
                _ => continue,
            };
            if tag.types.first().map(String::as_str) != Some("FloatProperty") {
                return Err(format!("Expected float for {}", tag.name));
            }
            let raw = tag
                .data
                .try_into()
                .map_err(|e| format!("Read {}: {e}", tag.name))?;
            let value = f32::from_le_bytes(raw);
            if !value.is_finite() || (value < 0. && tag.name != "FogHeightOffset") {
                return Err(format!("Invalid {} value {value}", tag.name));
            }
            *dest = value;
        }
        Ok(())
    }

    /// Bound editor input to physically meaningful densities and falloffs.
    pub fn clamp_to_valid_ranges(&mut self) {
        self.fog_density = self.fog_density.clamp(0., 10.);
        self.fog_height_falloff = self.fog_height_falloff.clamp(0., 2.);
    }
}
