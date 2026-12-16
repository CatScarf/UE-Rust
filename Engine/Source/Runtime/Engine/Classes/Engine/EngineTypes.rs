use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FLightingChannels {
    pub channel0: bool,
    pub channel1: bool,
    pub channel2: bool,
}

impl Default for FLightingChannels {
    /// Enable the default stencil channel for primitives and lights.
    fn default() -> Self {
        Self {
            channel0: true,
            channel1: false,
            channel2: false,
        }
    }
}

impl FLightingChannels {
    /// Resolve a nested lighting channel property with per-field inheritance.
    pub fn apply(&mut self, package: &FPackage, tag: &FPropertyTag<'_>) -> Result<(), String> {
        let mut reader = FArchive::new(tag.data);
        let fields = FPropertyTag::fields(
            &mut reader,
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read {} fields: {e}", tag.name))?;
        for field in fields {
            let value = match field.name.as_str() {
                "bChannel0" => &mut self.channel0,
                "bChannel1" => &mut self.channel1,
                "bChannel2" => &mut self.channel2,
                _ => continue,
            };
            if field.types.first().map(String::as_str) != Some("BoolProperty") {
                return Err(format!("Expected boolean lighting channel {}", field.name));
            }
            *value = field.flags & 16 != 0;
        }
        Ok(())
    }

    /// Pack the three channel bits in stencil order.
    pub fn mask(self) -> u8 {
        u8::from(self.channel0) | (u8::from(self.channel1) << 1) | (u8::from(self.channel2) << 2)
    }
}

pub struct FMeshNaniteSettings {
    pub enabled: bool,
    pub normal_precision: i32,
    pub position_precision: i32,
}

impl Default for FMeshNaniteSettings {
    /// Keep meshes without serialized Nanite data on the standard vertex path.
    fn default() -> Self {
        Self {
            enabled: false,
            normal_precision: -1,
            position_precision: i32::MIN,
        }
    }
}

impl FMeshNaniteSettings {
    /// Read the build settings from the owning static mesh, independent of the source payload.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let mut settings = Self::default();
        let Some(mesh) = package
            .exports
            .iter()
            .find(|item| item.asset && package.object(item.class) == Ok("StaticMesh"))
        else {
            return Ok(settings);
        };
        let tags = FPropertyTag::read(bytes, package, mesh)
            .map_err(|e| format!("Read mesh properties: {e}"))?;
        let Some(tag) = tags.iter().find(|field| field.name == "NaniteSettings") else {
            return Ok(settings);
        };
        let fields = FPropertyTag::fields(
            &mut FArchive::new(tag.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read Nanite settings: {e}"))?;
        for field in fields {
            match field.name.as_str() {
                "bEnabled" => settings.enabled = field.flags & 16 != 0,
                "PositionPrecision" => {
                    settings.position_precision = FArchive::new(field.data)
                        .i32("PositionPrecision")
                        .map_err(|e| format!("Read Nanite position precision: {e}"))?
                }
                "NormalPrecision" => {
                    settings.normal_precision = FArchive::new(field.data)
                        .i32("NormalPrecision")
                        .map_err(|e| format!("Read Nanite normal precision: {e}"))?
                }
                _ => {}
            }
        }
        Ok(settings)
    }
}

pub struct FMeshBuildSettings {
    pub max_lumen_mesh_cards: usize,
    pub generate_distance_field_as_if_two_sided: bool,
    pub distance_field_resolution_scale: f32,
    pub recompute_normals: bool,
    pub weighted_normals: bool,
    pub high_precision_basis: bool,
    pub full_precision_uv: bool,
    pub truncate_uv: bool,
}

impl Default for FMeshBuildSettings {
    /// Use the source model's build defaults before applying serialized overrides.
    fn default() -> Self {
        Self {
            max_lumen_mesh_cards: 12,
            generate_distance_field_as_if_two_sided: false,
            distance_field_resolution_scale: 1.,
            recompute_normals: true,
            weighted_normals: false,
            high_precision_basis: false,
            full_precision_uv: false,
            truncate_uv: false,
        }
    }
}

impl FMeshBuildSettings {
    /// Read the LOD zero build flags from the native static mesh source model array.
    pub fn base_lod(bytes: &[u8], package: &FPackage) -> Result<Option<Self>, String> {
        let Some(mesh) = package
            .exports
            .iter()
            .find(|e| e.asset && package.object(e.class) == Ok("StaticMesh"))
        else {
            return Ok(None);
        };
        let tags = FPropertyTag::read(bytes, package, mesh)
            .map_err(|e| format!("Read source properties: {e}"))?;
        let Some(models) = tags.iter().find(|t| t.name == "SourceModels") else {
            return Ok(None);
        };
        let version = package.summary.property_version();
        let lods = models
            .structures(&package.names, version, "StaticMeshSourceModel")
            .map_err(|e| format!("Read source LODs: {e}"))?;
        let Some(build) = lods
            .first()
            .and_then(|fields| fields.iter().find(|p| p.name == "BuildSettings"))
        else {
            return Ok(None);
        };
        let fields = FPropertyTag::fields(&mut FArchive::new(build.data), &package.names, version)
            .map_err(|e| format!("Read build settings: {e}"))?;
        let mut result = Self::default();
        for field in fields {
            let value = field.flags & 16 != 0;
            match field.name.as_str() {
                "MaxLumenMeshCards" => {
                    let budget = FArchive::new(field.data)
                        .i32("MaxLumenMeshCards")
                        .map_err(|e| format!("Read mesh card budget: {e}"))?;
                    result.max_lumen_mesh_cards = budget.max(0) as usize;
                }
                "DistanceFieldResolutionScale" => {
                    let scale = f32::from_le_bytes(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Read distance field resolution scale: {e}"))?,
                    );
                    if !scale.is_finite() {
                        return Err(format!("Invalid distance field resolution scale {scale}"));
                    }
                    result.distance_field_resolution_scale = scale;
                }
                "bGenerateDistanceFieldAsIfTwoSided" => {
                    result.generate_distance_field_as_if_two_sided = value
                }
                "bRecomputeNormals" => result.recompute_normals = value,
                "bComputeWeightedNormals" => result.weighted_normals = value,
                "bUseHighPrecisionTangentBasis" => result.high_precision_basis = value,
                "bUseFullPrecisionUVs" => result.full_precision_uv = value,
                "bUseBackwardsCompatibleF16TruncUVs" => result.truncate_uv = value,
                _ => {}
            }
        }
        Ok(Some(result))
    }

    /// Apply the selected static vertex UV format to every source texture coordinate.
    pub fn pack_uvs(&self, mesh: &mut mesh_description::FMeshDescription) {
        if self.full_precision_uv {
            return;
        }
        for channel in std::iter::once(&mut mesh.uv0).chain(&mut mesh.extra_uvs) {
            for value in channel.as_flattened_mut().as_flattened_mut() {
                *value = ue_core::float16::FFloat16::encode(*value, self.truncate_uv).value();
            }
        }
    }

    /// Round signed tangent components to the vertex buffer's normalized integer grid.
    pub fn pack_basis(&self, mesh: &mut mesh_description::FMeshDescription) {
        let scale = if self.high_precision_basis {
            32767.
        } else {
            127.
        };
        let quantize =
            |x: &mut f32| *x = (*x * scale + 0.5_f32).floor().clamp(-scale, scale) / scale;
        mesh.normals
            .as_flattened_mut()
            .as_flattened_mut()
            .iter_mut()
            .for_each(quantize);
        mesh.tangents
            .as_flattened_mut()
            .as_flattened_mut()
            .iter_mut()
            .for_each(quantize);
    }
}
