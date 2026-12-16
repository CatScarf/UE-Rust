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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENaniteFallbackTarget {
    #[default]
    Auto,
    PercentTriangles,
    RelativeError,
}

pub struct FMeshNaniteSettings {
    pub enabled: bool,
    pub normal_precision: i32,
    pub position_precision: i32,
    pub fallback_target: ENaniteFallbackTarget,
    pub fallback_percent_triangles: f32,
    pub fallback_relative_error: f32,
}

impl Default for FMeshNaniteSettings {
    /// Keep meshes without serialized Nanite data on the standard vertex path.
    fn default() -> Self {
        Self {
            enabled: false,
            normal_precision: -1,
            position_precision: i32::MIN,
            fallback_target: ENaniteFallbackTarget::Auto,
            fallback_percent_triangles: 1.,
            fallback_relative_error: 1.,
        }
    }
}

impl FMeshNaniteSettings {
    /// Read the build settings from the owning static mesh, independent of the source payload.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let Some(mesh) = package
            .exports
            .iter()
            .find(|item| item.asset && package.object(item.class) == Ok("StaticMesh"))
        else {
            return Ok(Self::default());
        };
        let tags = FPropertyTag::read(bytes, package, mesh)
            .map_err(|e| format!("Read mesh properties: {e}"))?;
        Self::from_tags(&tags, package)
            .map_err(|e| format!("Decode static mesh Nanite settings: {e}"))
    }

    /// Decode either an EnumProperty FName or a legacy ByteProperty for the fallback target.
    fn read_fallback_target(
        data: &[u8],
        package: &FPackage,
    ) -> Result<ENaniteFallbackTarget, String> {
        if data.len() == 1 {
            return Ok(match data[0] {
                1 => ENaniteFallbackTarget::PercentTriangles,
                2 => ENaniteFallbackTarget::RelativeError,
                _ => ENaniteFallbackTarget::Auto,
            });
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(data))
            .map_err(|e| format!("Resolve Nanite fallback target: {e}"))?;
        Ok(match name.rsplit("::").next().unwrap_or(name.as_str()) {
            "PercentTriangles" => ENaniteFallbackTarget::PercentTriangles,
            "RelativeError" => ENaniteFallbackTarget::RelativeError,
            _ => ENaniteFallbackTarget::Auto,
        })
    }

    /// Determine whether Nanite fallback decimation is active for this mesh.
    pub fn is_fallback_reduced(&self) -> bool {
        self.enabled
            && match self.fallback_target {
                ENaniteFallbackTarget::Auto => true,
                ENaniteFallbackTarget::PercentTriangles => self.fallback_percent_triangles < 1.,
                ENaniteFallbackTarget::RelativeError => self.fallback_relative_error > 0.,
            }
    }

    /// Resolve triangle ratio and relative error tolerance using UE6 fallback rules.
    pub fn fallback_parameters(&self) -> (f32, f32) {
        match self.fallback_target {
            ENaniteFallbackTarget::Auto => (1., 1.),
            ENaniteFallbackTarget::PercentTriangles => {
                (self.fallback_percent_triangles.clamp(0., 1.), 0.)
            }
            ENaniteFallbackTarget::RelativeError => (1., self.fallback_relative_error.max(0.)),
        }
    }

    /// Reuse the asset property stream when loading geometry and materials together.
    pub(crate) fn from_tags(tags: &[FPropertyTag<'_>], package: &FPackage) -> Result<Self, String> {
        let mut settings = Self::default();
        let Some(tag) = tags.iter().find(|field| field.name == "NaniteSettings") else {
            return Ok(settings);
        };
        let fields = FPropertyTag::fields(
            &mut FArchive::new(tag.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read Nanite settings: {e}"))?;
        let mut explicit_target = false;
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
                "FallbackTarget" => {
                    explicit_target = true;
                    settings.fallback_target = Self::read_fallback_target(field.data, package)?;
                }
                "FallbackPercentTriangles" => {
                    settings.fallback_percent_triangles = field
                        .data
                        .try_into()
                        .map(f32::from_le_bytes)
                        .map_err(|e| format!("Read Nanite fallback percent triangles: {e}"))?
                }
                "FallbackRelativeError" => {
                    settings.fallback_relative_error = field
                        .data
                        .try_into()
                        .map(f32::from_le_bytes)
                        .map_err(|e| format!("Read Nanite fallback relative error: {e}"))?
                }
                _ => {}
            }
        }
        if !explicit_target {
            if settings.fallback_relative_error != 1. {
                settings.fallback_target = ENaniteFallbackTarget::RelativeError;
            } else if settings.fallback_percent_triangles != 1. {
                settings.fallback_target = ENaniteFallbackTarget::PercentTriangles;
            }
        }
        Ok(settings)
    }
}

pub struct FMeshBuildSettings {
    pub build_scale: [f64; 3],
    pub legacy_tangent_scaling: bool,
    pub remove_degenerates: bool,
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
            build_scale: [1.; 3],
            legacy_tangent_scaling: false,
            remove_degenerates: true,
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
    /// Convert source settings into the static mesh builder's single-precision transform.
    pub fn vertex_builder(&self) -> mesh_builder::FStaticMeshBuilder {
        mesh_builder::FStaticMeshBuilder {
            scale: self.build_scale.map(|v| v as f32),
            legacy_tangent_scaling: self.legacy_tangent_scaling,
            remove_degenerates: self.remove_degenerates,
        }
    }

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
        Self::from_tags(&tags, package).map_err(|e| format!("Decode base build settings: {e}"))
    }

    /// Read the base LOD from the already decoded asset properties.
    pub(crate) fn from_tags(
        tags: &[FPropertyTag<'_>],
        package: &FPackage,
    ) -> Result<Option<Self>, String> {
        let Some(models) = tags.iter().find(|t| t.name == "SourceModels") else {
            return Ok(None);
        };
        let version = package.summary.property_version();
        let lods = models
            .structures(&package.names, version, "StaticMeshSourceModel")
            .map_err(|e| format!("Read source LODs: {e}"))?;
        let Some(record) = lods.first() else {
            return Ok(None);
        };
        let Some(mut settings) = Self::from_model(record, package)
            .map_err(|e| format!("Read LOD zero build settings: {e}"))?
        else {
            return Ok(None);
        };
        if package.summary.fortnite_main.is_none_or(|v| v < 127) {
            settings.legacy_tangent_scaling = settings.nonuniform_scale();
            for record in lods.iter().skip(1) {
                if settings.legacy_tangent_scaling {
                    break;
                }
                settings.legacy_tangent_scaling = Self::from_model(record, package)
                    .map_err(|e| format!("Resolve legacy tangent scaling: {e}"))?
                    .is_some_and(|s| s.nonuniform_scale());
            }
        } else {
            settings.legacy_tangent_scaling = tags
                .iter()
                .any(|f| f.name == "bUseLegacyTangentScaling" && f.flags & 16 != 0);
        }
        Ok(Some(settings))
    }

    /// Use the source model's double precision comparison before casting positions.
    fn nonuniform_scale(&self) -> bool {
        let [x, y, z] = self.build_scale;
        (x - y).abs() > 1e-4 || (y - z).abs() > 1e-4 || (x - z).abs() > 1e-4
    }

    /// Read the build metadata for one authored LOD.
    pub(crate) fn from_model(
        model: &[FPropertyTag<'_>],
        package: &FPackage,
    ) -> Result<Option<Self>, String> {
        let Some(build) = model.iter().find(|p| p.name == "BuildSettings") else {
            return Ok(None);
        };
        let fields = FPropertyTag::fields(
            &mut FArchive::new(build.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read build settings: {e}"))?;
        let mut result = Self::default();
        for field in fields {
            let value = field.flags & 16 != 0;
            match field.name.as_str() {
                "BuildScale3D" => {
                    result.build_scale =
                        ue_core::box_sphere_bounds::FBoxSphereBounds::read_extension(field.data)
                            .map_err(|e| format!("Decode source build scale: {e}"))?
                }
                "bRemoveDegenerates" => result.remove_degenerates = value,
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
