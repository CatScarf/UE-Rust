use crate::{FPostProcessSettings, FPostProcessTexture2D, FPostProcessTextureCube};
use crate::{FWeightedBlendable, partition::FWorldPartitionActorDesc};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::collections::BTreeMap;
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

#[derive(Debug)]
pub struct APostProcessVolume {
    pub enabled: bool,
    pub unbound: bool,
    pub priority: f32,
    pub blend_weight: f32,
    pub blend_radius: f32,
    pub guid: [u32; 4],
    pub bounds: Option<FVolumeBounds>,
    pub overrides: FPostProcessOverrides,
}

#[derive(Clone, Debug)]
pub struct FVolumeBounds {
    pub center: [f64; 3],
    pub orientation: FQuat,
    pub extent: [f64; 3],
    pub size: f64,
}

impl FVolumeBounds {
    /// Build world-space oriented bounds from a serialized brush actor descriptor and transform.
    pub fn from_desc(desc: &FWorldPartitionActorDesc, transform: FTransform) -> Option<Self> {
        desc.runtime.as_ref().or(desc.editor.as_ref()).map(|b| {
            let (center, dimensions) = b.world_box(transform);
            Self {
                center,
                orientation: transform.rotation.compose(b.rotation),
                extent: std::array::from_fn(|i| (b.extents[i] * transform.scale[i]).abs()),
                size: dimensions.into_iter().product(),
            }
        })
    }

    /// Measure distance to the oriented partition box in world units.
    pub fn distance(&self, point: [f32; 3]) -> f32 {
        let [x, y, z, w] = self.orientation.0;
        let local = FQuat([-x, -y, -z, w]).rotate(std::array::from_fn(|i| {
            f64::from(point[i]) - self.center[i]
        }));
        local
            .into_iter()
            .zip(self.extent)
            .map(|(x, r)| (x.abs() - r).max(0.).powi(2))
            .sum::<f64>()
            .sqrt() as f32
    }
}

impl Default for APostProcessVolume {
    /// Initialize the native brush volume defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            unbound: false,
            priority: 0.,
            blend_weight: 1.,
            blend_radius: 100.,
            guid: [0; 4],
            bounds: None,
            overrides: Default::default(),
        }
    }
}

impl APostProcessVolume {
    /// Resolve the brush owner's tagged settings and spatial descriptor.
    pub(crate) fn read(
        bytes: &[u8],
        desc: &FWorldPartitionActorDesc,
        transform: FTransform,
        assets: &[asset_registry::FAssetData],
    ) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Read volume package: {e}"))?;
        let tags = crate::AActor::actor_fields(&package, bytes, desc.guid, "PostProcessVolume")
            .map_err(|e| format!("Read brush owner: {e}"))?;
        let bounds = FVolumeBounds::from_desc(desc, transform);
        let mut volume = Self {
            bounds,
            guid: desc.guid,
            ..Self::default()
        };
        for tag in &tags {
            match tag.name.as_str() {
                "Priority" => volume.priority = scalar(tag)?,
                "BlendWeight" => volume.blend_weight = scalar(tag)?,
                "BlendRadius" => volume.blend_radius = scalar(tag)?,
                "bEnabled" => volume.enabled = flag(tag)?,
                "bUnbound" => volume.unbound = flag(tag)?,
                "VolumeGuid" => {
                    volume.guid = FArchive::new(tag.data)
                        .guid()
                        .map_err(|e| format!("Read volume sort GUID: {e}"))?
                }
                "Settings" => {
                    let fields = FPropertyTag::fields(
                        &mut FArchive::new(tag.data),
                        &package.names,
                        package.summary.ue5,
                    )
                    .map_err(|e| format!("Read post process settings: {e}"))?;
                    volume.overrides = FPostProcessOverrides::read(&package, &fields)
                        .map_err(|e| format!("Read volume overrides: {e}"))?;
                }
                _ => {}
            }
        }
        volume
            .overrides
            .resolve_volume_assets(&package, bytes, assets)
            .map_err(|e| format!("Read post process curve: {e}"))?;
        Ok(volume)
    }

    /// Apply broad regions before smaller regions at equal priority.
    pub fn compare(&self, other: &Self) -> std::cmp::Ordering {
        let size = |v: &Self| {
            if v.unbound {
                f64::MAX
            } else {
                v.bounds.as_ref().map_or(0., |b| b.size)
            }
        };
        self.priority
            .partial_cmp(&other.priority)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| other.unbound.cmp(&self.unbound))
            .then_with(|| size(other).total_cmp(&size(self)))
            .then_with(|| self.guid.cmp(&other.guid))
    }

    /// Attenuate enabled overrides outside the brush by the authored falloff radius.
    pub fn apply(&self, origin: [f32; 3], settings: &mut FPostProcessSettings) {
        if !self.enabled {
            return;
        }
        let mut weight = self.blend_weight.clamp(0., 1.);
        if !self.unbound {
            let Some(bounds) = &self.bounds else { return };
            let distance = bounds.distance(origin);
            if distance > self.blend_radius {
                return;
            }
            if self.blend_radius >= 1. {
                weight *= 1. - distance / self.blend_radius;
            }
        }
        if weight > 0. {
            self.overrides.blend(settings, weight);
        }
    }
}

/// Validate a packed bool tag before consuming its value bit.
fn flag(tag: &FPropertyTag<'_>) -> Result<bool, String> {
    if tag.types.first().is_some_and(|t| t == "BoolProperty") && tag.data.is_empty() {
        Ok(tag.flags & 16 != 0)
    } else {
        Err(format!("Invalid volume flag {}", tag.name))
    }
}

/// Reject non-finite scalar properties before sorting or blending.
fn scalar(tag: &FPropertyTag<'_>) -> Result<f32, String> {
    let value = f32::from_le_bytes(
        tag.data
            .try_into()
            .map_err(|_| format!("Invalid volume scalar width for {}", tag.name))?,
    );
    if tag.types.first().is_none_or(|t| t != "FloatProperty") || !value.is_finite() {
        return Err(format!("Invalid volume scalar {}", tag.name));
    }
    Ok(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FExposureCompensationCurve {
    pub samples: [u16; 64],
}

impl FExposureCompensationCurve {
    pub const MIN_EV100: f32 = -10.;
    pub const MAX_EV100: f32 = 20.;

    /// Sample the exposure multiplier at uniform EV100 intervals in the native R16F format.
    pub fn sample(curve: &crate::curve_float::UCurveFloat) -> Result<Self, String> {
        let mut samples = [0u16; 64];
        let step = (Self::MAX_EV100 - Self::MIN_EV100) / (samples.len() - 1) as f32;
        for (i, out) in samples.iter_mut().enumerate() {
            let ev = Self::MIN_EV100 + step * i as f32;
            let factor = 2_f32.powf(curve.eval(ev));
            if !factor.is_finite() || factor > 65504. {
                return Err(format!(
                    "Exposure multiplier {factor} exceeds half precision at EV100 {ev}"
                ));
            }
            *out = ue_core::float16::FFloat16::encode(factor, false).0;
        }
        Ok(Self { samples })
    }

    /// Map both endpoints to texel centers before linearly sampling the baked curve.
    pub fn scale_bias(&self) -> [f32; 2] {
        let count = self.samples.len() as f32;
        let scale = (count - 1.) / (count * (Self::MAX_EV100 - Self::MIN_EV100));
        [scale, 0.5 / count - Self::MIN_EV100 * scale]
    }
}

#[derive(Clone, Debug)]
pub enum EExposureCurveOverride {
    Clear,
    Reference(i32),
    Sampled(Box<FExposureCompensationCurve>),
}

impl EExposureCurveOverride {
    /// Distinguish explicit null assets from disabled overrides.
    fn read(field: Option<&FPropertyTag<'_>>) -> Result<Self, String> {
        let Some(tag) = field else {
            return Ok(Self::Clear);
        };
        let bytes = tag
            .data
            .try_into()
            .map_err(|_| format!("Invalid {} reference width {}", tag.name, tag.data.len()))?;
        Ok(match i32::from_le_bytes(bytes) {
            0 => Self::Clear,
            index => Self::Reference(index),
        })
    }

    /// Resolve a curve import against the same mount as its owning camera or volume.
    fn import(
        package: &FPackage,
        index: i32,
        resolve: impl FnOnce(&str) -> Result<std::path::PathBuf, String>,
    ) -> Result<crate::curve_float::UCurveFloat, String> {
        let name = package
            .object(index)
            .map_err(|e| format!("Resolve curve object {index}: {e}"))?;
        let path = package
            .imported_package(index)
            .map_err(|e| format!("Read curve package {name}: {e}"))?
            .ok_or_else(|| format!("Missing curve package for {name}"))?;
        let asset = resolve(path).map_err(|e| format!("Locate exposure curve {path}: {e}"))?;
        let bytes =
            std::fs::read(&asset).map_err(|e| format!("Read curve {}: {e}", asset.display()))?;
        let source =
            FPackage::read(&bytes).map_err(|e| format!("Decode curve package {path}: {e}"))?;
        crate::curve_float::UCurveFloat::from_package(&source, &bytes, name)
            .map_err(|e| format!("Load curve {path}.{name}: {e}"))
    }
}

impl FPostProcessOverrides {
    /// Finish curve imports while the package and its export payload are still available.
    pub(crate) fn resolve_exposure_curve(
        &mut self,
        package: &FPackage,
        bytes: &[u8],
        resolve: impl FnOnce(&str) -> Result<std::path::PathBuf, String>,
    ) -> Result<(), String> {
        let Some(EExposureCurveOverride::Reference(index)) = self.auto_exposure_bias_curve else {
            return Ok(());
        };
        let curve = if index > 0 {
            let name = package
                .object(index)
                .map_err(|e| format!("Find embedded curve: {e}"))?;
            crate::curve_float::UCurveFloat::from_package(package, bytes, name)
                .map_err(|e| format!("Load embedded curve {name}: {e}"))?
        } else {
            EExposureCurveOverride::import(package, index, resolve)
                .map_err(|e| format!("Import exposure curve: {e}"))?
        };
        let baked = FExposureCompensationCurve::sample(&curve)
            .map_err(|e| format!("Sample exposure curve {index}: {e}"))?;
        self.auto_exposure_bias_curve = Some(EExposureCurveOverride::Sampled(Box::new(baked)));
        Ok(())
    }

    /// Prefer registered asset paths for mounted game, engine and plugin packages.
    pub(crate) fn resolve_volume_assets(
        &mut self,
        package: &FPackage,
        bytes: &[u8],
        assets: &[asset_registry::FAssetData],
    ) -> Result<(), String> {
        self.resolve_exposure_curve(package, bytes, |path| {
            assets
                .iter()
                .find(|asset| asset.package_name.eq_ignore_ascii_case(path))
                .map(|asset| asset.path.clone())
                .ok_or_else(|| format!("No registered curve package {path}"))
        })
        .map_err(|e| format!("Resolve volume exposure assets: {e}"))
    }
}

#[derive(Clone, Debug)]
pub enum EPostProcessTextureOverride {
    Clear,
    Package(String),
    Loaded(FPostProcessTexture2D),
}

#[derive(Clone, Debug)]
pub enum EPostProcessCubeOverride {
    Clear,
    Package(String),
    Loaded(FPostProcessTextureCube),
}

impl EPostProcessCubeOverride {
    /// Resolve an HDR cubemap override package path into GPU half-float mips.
    fn resolve(
        &mut self,
        cache: &mut BTreeMap<String, FPostProcessTextureCube>,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        let Self::Package(path) = self else {
            return Ok(());
        };
        if let Some(cached) = cache.get(path.as_str()) {
            *self = Self::Loaded(cached.clone());
            return Ok(());
        }
        let file = resolve(path)
            .map_err(|e| format!("Locate ambient cubemap {path}: {e}"))?
            .ok_or_else(|| format!("Missing ambient cubemap {path}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let cube = crate::materials::texture::UTexture2D::half_float_cube_source(&bytes)
            .map_err(|e| format!("Decode ambient cubemap {path}: {e}"))?;
        let size = u32::try_from(cube.width)
            .map_err(|e| format!("Cube {path} extent {} overflow: {e}", cube.width))?;
        let mips = cube.mip_chain();
        let mut hasher = blake3::Hasher::new();
        hasher.update(&size.to_le_bytes());
        for level in &mips {
            hasher.update(level);
        }
        let digest = u64::from_le_bytes(
            hasher.finalize().as_bytes()[..8]
                .try_into()
                .unwrap_or([0; 8]),
        );
        let entry = FPostProcessTextureCube {
            digest,
            size,
            mips: std::sync::Arc::from(mips),
        };
        cache.insert(path.clone(), entry.clone());
        *self = Self::Loaded(entry);
        Ok(())
    }
}

#[derive(Clone)]
pub struct FPostProcessBlendable {
    pub weight: f32,
    pub path: Option<String>,
    pub program: Option<std::sync::Arc<crate::material_compiler::FMaterialProgram>>,
}

impl std::fmt::Debug for FPostProcessBlendable {
    /// Summarize authored blendable material path, weight, and compilation readiness.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FPostProcessBlendable")
            .field("weight", &self.weight)
            .field("path", &self.path)
            .field("compiled", &self.program.is_some())
            .finish()
    }
}

impl FPostProcessBlendable {
    /// Decode WeightedBlendables array items from a PostProcessSettings property tag list.
    fn read_list(package: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Vec<Self>, String> {
        let Some(outer) = fields.iter().find(|t| t.name == "WeightedBlendables") else {
            return Ok(Vec::new());
        };
        let inner = FPropertyTag::fields(
            &mut FArchive::new(outer.data),
            &package.names,
            package.summary.ue5,
        )
        .map_err(|e| format!("Read WeightedBlendables struct: {e}"))?;
        let Some(array) = inner.iter().find(|t| t.name == "Array") else {
            return Ok(Vec::new());
        };
        let entries = array
            .structures(&package.names, package.summary.ue5, "WeightedBlendable")
            .map_err(|e| format!("Read WeightedBlendables.Array: {e}"))?;
        let mut out = Vec::with_capacity(entries.len());
        for fields in entries {
            let mut weight = -1.;
            let mut path = None;
            for field in fields {
                if field.name == "Weight" {
                    weight = scalar(&field)?;
                } else if field.name == "Object" {
                    let index = field.object_index()?;
                    if index < 0 {
                        let pkg = package
                            .imported_package(index)
                            .map_err(|e| format!("Blendable import {index}: {e}"))?
                            .ok_or_else(|| format!("Missing blendable import {index}"))?;
                        path = Some(pkg.to_owned());
                    }
                }
            }
            out.push(Self {
                weight,
                path,
                program: None,
            });
        }
        Ok(out)
    }

    /// Compile unique WeightedBlendable material assets once per scene load.
    fn resolve(
        &mut self,
        cache: &mut BTreeMap<
            String,
            Option<std::sync::Arc<crate::material_compiler::FMaterialProgram>>,
        >,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        if self.weight <= 0. {
            return Ok(());
        }
        if let Some(cached) = cache.get(path) {
            self.program = cached.clone();
            return Ok(());
        }
        let program = match resolve(path).map_err(|e| format!("Locate blendable {path}: {e}"))? {
            Some(file) => {
                let prog =
                    crate::material_input::FMaterialGraph::load_program(&file, Some(path), resolve)
                        .map_err(|e| format!("Compile blendable {path}: {e}"))?;
                (prog.domain == crate::material_compiler::EMaterialDomain::PostProcess)
                    .then(|| std::sync::Arc::new(prog))
            }
            None => None,
        };
        cache.insert(path.to_owned(), program.clone());
        self.program = program;
        Ok(())
    }
}

impl EPostProcessTextureOverride {
    /// Distinguish explicit null texture overrides from imported external assets.
    fn read(package: &FPackage, field: Option<&FPropertyTag<'_>>) -> Result<Self, String> {
        let Some(tag) = field else {
            return Ok(Self::Clear);
        };
        let index = tag.object_index()?;
        if index == 0 {
            return Ok(Self::Clear);
        }
        let path = package
            .imported_package(index)
            .map_err(|e| format!("Read post process texture package {index}: {e}"))?
            .ok_or_else(|| format!("Missing post process texture package {index}"))?;
        Ok(Self::Package(path.to_owned()))
    }

    /// Decode an imported 2D texture once into packed RGBA8 texels keyed by content digest.
    fn resolve(
        &mut self,
        cache: &mut BTreeMap<String, FPostProcessTexture2D>,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        let Self::Package(path) = self else {
            return Ok(());
        };
        if let Some(cached) = cache.get(path.as_str()) {
            *self = Self::Loaded(cached.clone());
            return Ok(());
        }
        let file = resolve(path)
            .map_err(|e| format!("Locate post process texture {path}: {e}"))?
            .ok_or_else(|| format!("Missing post process texture {path}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let (thumbnail, srgb) = crate::materials::texture::UTexture2D::source_with_gamma(&bytes)
            .map_err(|e| format!("Load post process texture {path}: {e}"))?;
        let decoded = image_wrapper::FImage::decode(&thumbnail)
            .map_err(|e| format!("Decode post process texture {path}: {e}"))?;
        let mut rgba = Vec::with_capacity(decoded.pixels.len() * 4);
        for [b, g, r, a] in decoded.pixels {
            rgba.extend_from_slice(&[r, g, b, a]);
        }
        let extent = [decoded.width as u32, decoded.height as u32];
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[u8::from(srgb)]);
        hasher.update(&extent[0].to_le_bytes());
        hasher.update(&extent[1].to_le_bytes());
        hasher.update(&rgba);
        let digest = u64::from_le_bytes(
            hasher.finalize().as_bytes()[..8]
                .try_into()
                .unwrap_or([0; 8]),
        );
        let texture = FPostProcessTexture2D {
            digest,
            extent,
            srgb,
            rgba: std::sync::Arc::from(rgba),
        };
        cache.insert(path.clone(), texture.clone());
        *self = Self::Loaded(texture);
        Ok(())
    }
}

#[derive(Clone, Default, Debug)]
pub struct FPostProcessOverrides {
    pub lumen_gi: Option<bool>,
    pub lumen_final_gather_quality: Option<f32>,
    pub lumen_final_gather_lighting_update_speed: Option<f32>,
    pub lumen_ambient_occlusion_intensity: Option<f32>,
    pub lumen_scene_detail: Option<f32>,
    pub lumen_scene_view_distance: Option<f32>,
    pub lumen_diffuse_color_boost: Option<f32>,
    pub lumen_scene_lighting_quality: Option<f32>,
    pub lumen_scene_lighting_update_speed: Option<f32>,
    pub lumen_max_trace_distance: Option<f32>,
    pub lumen_skylight_leaking: Option<f32>,
    pub lumen_skylight_leaking_tint: Option<[f32; 4]>,
    pub lumen_full_skylight_leaking_distance: Option<f32>,
    pub lumen_reflection_quality: Option<f32>,
    pub reflection_method: Option<crate::EReflectionMethod>,
    pub lumen_final_gather_screen_traces: Option<bool>,
    pub lumen_reflections_screen_traces: Option<bool>,
    pub lumen_max_roughness_to_trace_reflections: Option<f32>,
    pub screen_space_reflection_intensity: Option<f32>,
    pub screen_space_reflection_max_roughness: Option<f32>,
    pub screen_space_reflection_quality: Option<f32>,
    pub film_slope: Option<f32>,
    pub film_toe: Option<f32>,
    pub film_shoulder: Option<f32>,
    pub film_black_clip: Option<f32>,
    pub film_white_clip: Option<f32>,
    pub auto_exposure_bias: Option<f32>,
    pub auto_exposure_bias_curve: Option<EExposureCurveOverride>,
    pub auto_exposure_method: Option<crate::EAutoExposureMethod>,
    pub auto_exposure_apply_physical_camera_exposure: Option<bool>,
    pub camera_shutter_speed: Option<f32>,
    pub camera_iso: Option<f32>,
    pub depth_of_field_fstop: Option<f32>,
    pub auto_exposure_low_percent: Option<f32>,
    pub auto_exposure_high_percent: Option<f32>,
    pub auto_exposure_min_brightness: Option<f32>,
    pub auto_exposure_max_brightness: Option<f32>,
    pub auto_exposure_speed_up: Option<f32>,
    pub auto_exposure_speed_down: Option<f32>,
    pub histogram_log_min: Option<f32>,
    pub histogram_log_max: Option<f32>,
    pub bloom_intensity: Option<f32>,
    pub bloom_gaussian_intensity: Option<f32>,
    pub bloom_threshold: Option<f32>,
    pub bloom_size_scale: Option<f32>,
    pub bloom_sizes: [Option<f32>; 6],
    pub bloom_tints: [Option<[f32; 3]>; 6],
    pub bloom_dirt_mask: Option<EPostProcessTextureOverride>,
    pub bloom_dirt_mask_intensity: Option<f32>,
    pub bloom_dirt_mask_tint: Option<[f32; 3]>,
    pub vignette_intensity: Option<f32>,
    pub is_temperature_white_balance: Option<bool>,
    pub white_temp: Option<f32>,
    pub white_tint: Option<f32>,
    pub scene_color_tint: Option<[f32; 3]>,
    pub color_grading_intensity: Option<f32>,
    pub color_grading_lut: Option<EPostProcessTextureOverride>,
    pub scene_fringe_intensity: Option<f32>,
    pub chromatic_aberration_start_offset: Option<f32>,
    pub blue_correction: Option<f32>,
    pub tone_curve_amount: Option<f32>,
    pub color_grading: [Option<[f32; 4]>; 20],
    pub color_correction_shadows_max: Option<f32>,
    pub color_correction_highlights_min: Option<f32>,
    pub color_correction_highlights_max: Option<f32>,
    pub expand_gamut: Option<f32>,
    pub ambient_cubemap: Option<EPostProcessCubeOverride>,
    pub ambient_cubemap_intensity: Option<f32>,
    pub ambient_cubemap_tint: Option<[f32; 3]>,
    pub lens_flare_intensity: Option<f32>,
    pub lens_flare_tint: Option<[f32; 3]>,
    pub lens_flare_tints: Option<[[f32; 4]; 8]>,
    pub lens_flare_bokeh_size: Option<f32>,
    pub lens_flare_threshold: Option<f32>,
    pub lens_flare_bokeh_shape: Option<EPostProcessTextureOverride>,
    pub motion_blur_amount: Option<f32>,
    pub motion_blur_max: Option<f32>,
    pub motion_blur_target_fps: Option<i32>,
    pub motion_blur_per_object_size: Option<f32>,
    pub weighted_blendables: Vec<FPostProcessBlendable>,
}

impl FPostProcessOverrides {
    /// Resolve a serialized grading vector into its range and operator.
    fn grading_index(key: &str) -> Option<usize> {
        let field = key.strip_prefix("Color")?;
        let (range, op) = ["Shadows", "Midtones", "Highlights"]
            .into_iter()
            .enumerate()
            .find_map(|(i, suffix)| field.strip_suffix(suffix).map(|s| (i + 1, s)))
            .unwrap_or((0, field));
        let component = match op {
            "Saturation" => 0,
            "Contrast" => 1,
            "Gamma" => 2,
            "Gain" => 3,
            "Offset" => 4,
            _ => return None,
        };
        Some(range * 5 + component)
    }

    /// Accept both legacy float and large-world double FVector4 property payloads.
    fn grading_vector(data: &[u8]) -> Result<[f32; 4], String> {
        let mut values = [0.; 4];
        match data.len() {
            16 => {
                for (out, b) in values.iter_mut().zip(data.as_chunks::<4>().0) {
                    *out = f32::from_le_bytes(*b);
                }
            }
            32 => {
                for (out, b) in values.iter_mut().zip(data.as_chunks::<8>().0) {
                    *out = f64::from_le_bytes(*b) as f32;
                }
            }
            n => {
                return Err(format!(
                    "Expected four grading channels, received {n} bytes"
                ));
            }
        }
        if !values.into_iter().all(f32::is_finite) {
            return Err("Invalid color grading channel".into());
        }
        Ok(values)
    }

    /// Decode a three-channel linear color tag while validating finite channels.
    fn linear_color3(tag: &FPropertyTag<'_>) -> Result<[f32; 3], String> {
        if tag.data.len() != 16 {
            return Err(format!("Invalid linear color for {}", tag.name));
        }
        let mut color = [0.; 3];
        for (channel, bytes) in color
            .iter_mut()
            .zip(tag.data.as_chunks::<4>().0.iter().take(3))
        {
            *channel = f32::from_le_bytes(*bytes);
            if !channel.is_finite() {
                return Err(format!("Non-finite {}", tag.name));
            }
        }
        Ok(color)
    }

    /// Load and hash any imported 2D post-process LUT, bloom dirt mask, or bokeh textures.
    pub fn resolve_textures(
        &mut self,
        cache: &mut BTreeMap<String, FPostProcessTexture2D>,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        for slot in [
            &mut self.color_grading_lut,
            &mut self.bloom_dirt_mask,
            &mut self.lens_flare_bokeh_shape,
        ] {
            if let Some(entry) = slot.as_mut() {
                entry.resolve(cache, resolve)?;
            }
        }
        Ok(())
    }

    /// Resolve all volume 2D textures, ambient cubemaps, and post-process blendable materials.
    pub fn resolve_media(
        &mut self,
        textures_2d: &mut BTreeMap<String, FPostProcessTexture2D>,
        cubemaps: &mut BTreeMap<String, FPostProcessTextureCube>,
        materials: &mut BTreeMap<
            String,
            Option<std::sync::Arc<crate::material_compiler::FMaterialProgram>>,
        >,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        self.resolve_textures(textures_2d, resolve)?;
        if let Some(cube) = self.ambient_cubemap.as_mut() {
            cube.resolve(cubemaps, resolve)?;
        }
        for blendable in &mut self.weighted_blendables {
            blendable.resolve(materials, resolve)?;
        }
        Ok(())
    }

    /// Preserve enabled overrides even when the serialized value equals the struct default.
    pub fn read(package: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut values = Self::default();
        let defaults = FPostProcessSettings::default();
        if let Some(cube) = fields.iter().find(|p| p.name == "AmbientCubemap") {
            let index = cube.object_index()?;
            values.ambient_cubemap = Some(if index == 0 {
                EPostProcessCubeOverride::Clear
            } else {
                let pkg = package
                    .imported_package(index)
                    .map_err(|e| format!("Read AmbientCubemap {index}: {e}"))?
                    .ok_or_else(|| format!("Missing AmbientCubemap {index}"))?;
                EPostProcessCubeOverride::Package(pkg.to_owned())
            });
        }
        values.weighted_blendables = FPostProcessBlendable::read_list(package, fields)?;
        for tag in fields {
            let Some(key) = tag.name.strip_prefix("bOverride_") else {
                continue;
            };
            if !flag(tag).map_err(|e| format!("Read override {key}: {e}"))? {
                continue;
            }
            let value = fields.iter().find(|p| p.name == key);
            if key == "LumenSkylightLeakingTint" {
                values.lumen_skylight_leaking_tint = Some(
                    value
                        .map(|tag| Self::grading_vector(tag.data))
                        .transpose()
                        .map_err(|e| format!("Read skylight leaking tint: {e}"))?
                        .unwrap_or(defaults.lumen_skylight_leaking_tint),
                );
                continue;
            }
            if let Some(index) = Self::grading_index(key) {
                values.color_grading[index] = Some(
                    value
                        .map(|tag| Self::grading_vector(tag.data))
                        .transpose()
                        .map_err(|e| format!("Decode {key}: {e}"))?
                        .unwrap_or(defaults.color_grading[index]),
                );
                continue;
            }
            if key == "AutoExposureBiasCurve" {
                values.auto_exposure_bias_curve = Some(
                    EExposureCurveOverride::read(value)
                        .map_err(|e| format!("Read exposure bias curve: {e}"))?,
                );
                continue;
            }
            if let Some(field) = key.strip_prefix("Bloom")
                && let Some((digit, kind)) = field.split_at_checked(1)
                && let Ok(index @ 1..=6) = digit.parse::<usize>()
            {
                let i = index - 1;
                if kind == "Size" {
                    values.bloom_sizes[i] = Some(
                        value
                            .map(scalar)
                            .transpose()
                            .map_err(|e| format!("Read {key}: {e}"))?
                            .unwrap_or(defaults.bloom_sizes[i]),
                    );
                    continue;
                }
                if kind == "Tint" {
                    values.bloom_tints[i] = Some(
                        value
                            .map(Self::linear_color3)
                            .transpose()?
                            .unwrap_or(defaults.bloom_tints[i]),
                    );
                    continue;
                }
            }
            if key == "TemperatureType" {
                values.is_temperature_white_balance = Some(if let Some(field) = value {
                    let name = package
                        .names
                        .resolve(&mut FArchive::new(field.data))
                        .map_err(|e| format!("Read white balance type: {e}"))?;
                    match name.rsplit("::").next() {
                        Some("TEMP_WhiteBalance" | "0") => true,
                        Some("TEMP_ColorTemperature" | "1") => false,
                        _ => return Err(format!("Unknown temperature type {name}")),
                    }
                } else {
                    defaults.is_temperature_white_balance
                });
                continue;
            }
            if key == "SceneColorTint" {
                values.scene_color_tint = Some(
                    value
                        .map(Self::linear_color3)
                        .transpose()?
                        .unwrap_or(defaults.scene_color_tint),
                );
                continue;
            }
            if key == "BloomDirtMaskTint" {
                values.bloom_dirt_mask_tint = Some(
                    value
                        .map(Self::linear_color3)
                        .transpose()?
                        .unwrap_or(defaults.bloom_dirt_mask_tint),
                );
                continue;
            }
            if key == "ColorGradingLUT" {
                values.color_grading_lut = Some(
                    EPostProcessTextureOverride::read(package, value)
                        .map_err(|e| format!("Read ColorGradingLUT: {e}"))?,
                );
                continue;
            }
            if key == "BloomDirtMask" {
                values.bloom_dirt_mask = Some(
                    EPostProcessTextureOverride::read(package, value)
                        .map_err(|e| format!("Read BloomDirtMask: {e}"))?,
                );
                continue;
            }
            if key == "LensFlareBokehShape" {
                values.lens_flare_bokeh_shape = Some(
                    EPostProcessTextureOverride::read(package, value)
                        .map_err(|e| format!("Read LensFlareBokehShape: {e}"))?,
                );
                continue;
            }
            if key == "AmbientCubemapTint" {
                values.ambient_cubemap_tint = Some(
                    value
                        .map(Self::linear_color3)
                        .transpose()?
                        .unwrap_or(defaults.ambient_cubemap_tint),
                );
                continue;
            }
            if key == "LensFlareTint" {
                values.lens_flare_tint = Some(
                    value
                        .map(Self::linear_color3)
                        .transpose()?
                        .unwrap_or(defaults.lens_flare_tint),
                );
                continue;
            }
            if key == "LensFlareTints" {
                let mut tints = defaults.lens_flare_tints;
                for item in fields
                    .iter()
                    .filter(|p| p.name == "LensFlareTints" && p.index < 8)
                {
                    if item.data.len() != 16 {
                        return Err("Invalid LensFlareTints element".into());
                    }
                    let mut rgba = [0.; 4];
                    for (dst, b) in rgba.iter_mut().zip(item.data.as_chunks::<4>().0) {
                        *dst = f32::from_le_bytes(*b);
                        if !dst.is_finite() {
                            return Err("Non-finite LensFlareTints channel".into());
                        }
                    }
                    tints[item.index] = rgba;
                }
                values.lens_flare_tints = Some(tints);
                continue;
            }
            if key == "MotionBlurTargetFPS" {
                let fps = if let Some(field) = value {
                    FArchive::new(field.data)
                        .i32("MotionBlurTargetFPS")
                        .map_err(|e| format!("Read MotionBlurTargetFPS: {e}"))?
                } else {
                    defaults.motion_blur_target_fps
                };
                values.motion_blur_target_fps = Some(fps);
                continue;
            }
            if key == "AutoExposureMethod" {
                values.auto_exposure_method = Some(if let Some(method) = value {
                    let name = package
                        .names
                        .resolve(&mut FArchive::new(method.data))
                        .map_err(|e| format!("Exposure method: {e}"))?;
                    crate::EAutoExposureMethod::parse(&name)?
                } else {
                    defaults.auto_exposure_method
                });
                continue;
            }
            if key == "AutoExposureApplyPhysicalCameraExposure" {
                values.auto_exposure_apply_physical_camera_exposure = Some(
                    value
                        .map(flag)
                        .transpose()
                        .map_err(|e| format!("Read physical camera exposure flag: {e}"))?
                        .unwrap_or(defaults.auto_exposure_apply_physical_camera_exposure),
                );
                continue;
            }
            if key == "ReflectionMethod" {
                let method = if let Some(field) = value {
                    let name = package
                        .names
                        .resolve(&mut FArchive::new(field.data))
                        .map_err(|e| format!("Read reflection method name: {e}"))?;
                    crate::EReflectionMethod::parse(&name)
                        .map_err(|e| format!("Volume reflection override: {e}"))?
                } else {
                    defaults.reflection_method
                };
                values.reflection_method = Some(method);
                continue;
            }
            if key == "LumenFinalGatherScreenTraces" {
                values.lumen_final_gather_screen_traces = Some(
                    value
                        .map(flag)
                        .transpose()
                        .map_err(|e| format!("Read final gather screen traces: {e}"))?
                        .unwrap_or(defaults.lumen_final_gather_screen_traces),
                );
                continue;
            }
            if key == "LumenReflectionsScreenTraces" {
                values.lumen_reflections_screen_traces = Some(
                    value
                        .map(flag)
                        .transpose()
                        .map_err(|e| format!("Read reflection screen traces: {e}"))?
                        .unwrap_or(defaults.lumen_reflections_screen_traces),
                );
                continue;
            }
            if key == "DynamicGlobalIlluminationMethod" {
                values.lumen_gi = Some(if let Some(field) = value {
                    let name = package
                        .names
                        .resolve(&mut FArchive::new(field.data))
                        .map_err(|e| format!("Read GI method: {e}"))?;
                    name.rsplit("::").next() == Some("Lumen")
                } else {
                    defaults.lumen_gi
                });
                continue;
            }
            let (dest, default) = match key {
                "LumenReflectionQuality" => (
                    &mut values.lumen_reflection_quality,
                    defaults.lumen_reflection_quality,
                ),
                "LumenSceneDetail" => (&mut values.lumen_scene_detail, defaults.lumen_scene_detail),
                "LumenSceneViewDistance" => (
                    &mut values.lumen_scene_view_distance,
                    defaults.lumen_scene_view_distance,
                ),
                "LumenDiffuseColorBoost" => (
                    &mut values.lumen_diffuse_color_boost,
                    defaults.lumen_diffuse_color_boost,
                ),
                "LumenSceneLightingQuality" => (
                    &mut values.lumen_scene_lighting_quality,
                    defaults.lumen_scene_lighting_quality,
                ),
                "LumenSceneLightingUpdateSpeed" => (
                    &mut values.lumen_scene_lighting_update_speed,
                    defaults.lumen_scene_lighting_update_speed,
                ),
                "LumenSkylightLeaking" => (
                    &mut values.lumen_skylight_leaking,
                    defaults.lumen_skylight_leaking,
                ),
                "LumenFullSkylightLeakingDistance" => (
                    &mut values.lumen_full_skylight_leaking_distance,
                    defaults.lumen_full_skylight_leaking_distance,
                ),
                "LumenMaxTraceDistance" => (
                    &mut values.lumen_max_trace_distance,
                    defaults.lumen_max_trace_distance,
                ),
                "LumenFinalGatherQuality" => (
                    &mut values.lumen_final_gather_quality,
                    defaults.lumen_final_gather_quality,
                ),
                "LumenAmbientOcclusionIntensity" => (
                    &mut values.lumen_ambient_occlusion_intensity,
                    defaults.lumen_ambient_occlusion_intensity,
                ),
                "LumenFinalGatherLightingUpdateSpeed" => (
                    &mut values.lumen_final_gather_lighting_update_speed,
                    defaults.lumen_final_gather_lighting_update_speed,
                ),
                "LumenMaxRoughnessToTraceReflections" => (
                    &mut values.lumen_max_roughness_to_trace_reflections,
                    defaults.lumen_max_roughness_to_trace_reflections,
                ),
                "ScreenSpaceReflectionIntensity" => (
                    &mut values.screen_space_reflection_intensity,
                    defaults.screen_space_reflection_intensity,
                ),
                "ScreenSpaceReflectionMaxRoughness" => (
                    &mut values.screen_space_reflection_max_roughness,
                    defaults.screen_space_reflection_max_roughness,
                ),
                "ScreenSpaceReflectionQuality" => (
                    &mut values.screen_space_reflection_quality,
                    defaults.screen_space_reflection_quality,
                ),
                "FilmSlope" => (&mut values.film_slope, defaults.film_slope),
                "FilmToe" => (&mut values.film_toe, defaults.film_toe),
                "FilmShoulder" => (&mut values.film_shoulder, defaults.film_shoulder),
                "FilmBlackClip" => (&mut values.film_black_clip, defaults.film_black_clip),
                "FilmWhiteClip" => (&mut values.film_white_clip, defaults.film_white_clip),
                "AutoExposureLowPercent" => (
                    &mut values.auto_exposure_low_percent,
                    defaults.auto_exposure_low_percent,
                ),
                "AutoExposureHighPercent" => (
                    &mut values.auto_exposure_high_percent,
                    defaults.auto_exposure_high_percent,
                ),
                "AutoExposureMinBrightness" => (
                    &mut values.auto_exposure_min_brightness,
                    defaults.auto_exposure_min_brightness,
                ),
                "AutoExposureMaxBrightness" => (
                    &mut values.auto_exposure_max_brightness,
                    defaults.auto_exposure_max_brightness,
                ),
                "AutoExposureSpeedUp" => (
                    &mut values.auto_exposure_speed_up,
                    defaults.auto_exposure_speed_up,
                ),
                "AutoExposureSpeedDown" => (
                    &mut values.auto_exposure_speed_down,
                    defaults.auto_exposure_speed_down,
                ),
                "HistogramLogMin" => (&mut values.histogram_log_min, defaults.histogram_log_min),
                "HistogramLogMax" => (&mut values.histogram_log_max, defaults.histogram_log_max),
                "AutoExposureBias" => (&mut values.auto_exposure_bias, defaults.auto_exposure_bias),
                "CameraShutterSpeed" => (
                    &mut values.camera_shutter_speed,
                    defaults.camera_shutter_speed,
                ),
                "CameraISO" => (&mut values.camera_iso, defaults.camera_iso),
                "DepthOfFieldFstop" => (
                    &mut values.depth_of_field_fstop,
                    defaults.depth_of_field_fstop,
                ),
                "BloomIntensity" => (&mut values.bloom_intensity, defaults.bloom_intensity),
                "BloomGaussianIntensity" => (
                    &mut values.bloom_gaussian_intensity,
                    defaults.bloom_gaussian_intensity,
                ),
                "BloomThreshold" => (&mut values.bloom_threshold, defaults.bloom_threshold),
                "BloomSizeScale" => (&mut values.bloom_size_scale, defaults.bloom_size_scale),
                "BloomDirtMaskIntensity" => (
                    &mut values.bloom_dirt_mask_intensity,
                    defaults.bloom_dirt_mask_intensity,
                ),
                "WhiteTemp" => (&mut values.white_temp, defaults.white_temp),
                "WhiteTint" => (&mut values.white_tint, defaults.white_tint),
                "ColorGradingIntensity" => (
                    &mut values.color_grading_intensity,
                    defaults.color_grading_intensity,
                ),
                "SceneFringeIntensity" => (
                    &mut values.scene_fringe_intensity,
                    defaults.scene_fringe_intensity,
                ),
                "ChromaticAberrationStartOffset" => (
                    &mut values.chromatic_aberration_start_offset,
                    defaults.chromatic_aberration_start_offset,
                ),
                "VignetteIntensity" => {
                    (&mut values.vignette_intensity, defaults.vignette_intensity)
                }
                "BlueCorrection" => (&mut values.blue_correction, defaults.blue_correction),
                "ToneCurveAmount" => (&mut values.tone_curve_amount, defaults.tone_curve_amount),
                "ColorCorrectionShadowsMax" => (
                    &mut values.color_correction_shadows_max,
                    defaults.color_correction_shadows_max,
                ),
                "ColorCorrectionHighlightsMin" => (
                    &mut values.color_correction_highlights_min,
                    defaults.color_correction_highlights_min,
                ),
                "ColorCorrectionHighlightsMax" => (
                    &mut values.color_correction_highlights_max,
                    defaults.color_correction_highlights_max,
                ),
                "ExpandGamut" => (&mut values.expand_gamut, defaults.expand_gamut),
                "AmbientCubemapIntensity" => (
                    &mut values.ambient_cubemap_intensity,
                    defaults.ambient_cubemap_intensity,
                ),
                "LensFlareIntensity" => (
                    &mut values.lens_flare_intensity,
                    defaults.lens_flare_intensity,
                ),
                "LensFlareBokehSize" => (
                    &mut values.lens_flare_bokeh_size,
                    defaults.lens_flare_bokeh_size,
                ),
                "LensFlareThreshold" => (
                    &mut values.lens_flare_threshold,
                    defaults.lens_flare_threshold,
                ),
                "MotionBlurAmount" => (&mut values.motion_blur_amount, defaults.motion_blur_amount),
                "MotionBlurMax" => (&mut values.motion_blur_max, defaults.motion_blur_max),
                "MotionBlurPerObjectSize" => (
                    &mut values.motion_blur_per_object_size,
                    defaults.motion_blur_per_object_size,
                ),
                _ => continue,
            };
            *dest = Some(
                value
                    .map(scalar)
                    .transpose()
                    .map_err(|e| format!("Read override {key}: {e}"))?
                    .unwrap_or(default),
            );
        }
        Ok(values)
    }

    /// Interpolate numeric overrides and replace discrete choices at positive weight.
    pub(crate) fn blend(&self, settings: &mut FPostProcessSettings, weight: f32) {
        if weight <= 0. {
            return;
        }
        let weight = weight.min(1.);
        for (target, override_value) in settings.color_grading.iter_mut().zip(&self.color_grading) {
            if let Some(value) = override_value {
                for (channel, &end) in target.iter_mut().zip(value) {
                    *channel += (end - *channel) * weight;
                }
            }
        }
        match &self.auto_exposure_bias_curve {
            Some(EExposureCurveOverride::Clear) => settings.auto_exposure_bias_curve = None,
            Some(EExposureCurveOverride::Sampled(table)) => {
                settings.auto_exposure_bias_curve = Some(**table)
            }
            _ => {}
        }
        if let Some(method) = self.auto_exposure_method {
            settings.auto_exposure_method = method
        }
        if let Some(apply) = self.auto_exposure_apply_physical_camera_exposure {
            settings.auto_exposure_apply_physical_camera_exposure = apply
        }
        if let Some(lumen) = self.lumen_gi {
            settings.lumen_gi = lumen;
        }
        if let Some(method) = self.reflection_method {
            settings.reflection_method = method;
        }
        if let Some(enabled) = self.lumen_final_gather_screen_traces {
            settings.lumen_final_gather_screen_traces = enabled;
        }
        if let Some(enabled) = self.lumen_reflections_screen_traces {
            settings.lumen_reflections_screen_traces = enabled;
        }
        if let Some(wb) = self.is_temperature_white_balance {
            settings.is_temperature_white_balance = wb;
        }
        if let Some(fps) = self.motion_blur_target_fps {
            settings.motion_blur_target_fps = fps;
        }
        Self::blend_texture_override(&self.color_grading_lut, &mut settings.color_grading_lut);
        Self::blend_texture_override(&self.bloom_dirt_mask, &mut settings.bloom_dirt_mask);
        Self::blend_texture_override(
            &self.lens_flare_bokeh_shape,
            &mut settings.lens_flare_bokeh_shape,
        );
        if let (Some(EPostProcessCubeOverride::Loaded(cube)), Some(intensity)) =
            (&self.ambient_cubemap, self.ambient_cubemap_intensity)
        {
            let tint = self.ambient_cubemap_tint.unwrap_or([1.; 3]);
            let color = tint.map(|c| c * intensity.max(0.));
            settings.update_ambient_cubemap_entry(cube.clone(), color, weight);
        }
        for entry in &self.weighted_blendables {
            let local_weight = entry.weight.min(1.) * weight;
            if local_weight > 0.
                && let Some(program) = &entry.program
            {
                settings.weighted_blendables.push(FWeightedBlendable {
                    weight: local_weight,
                    program: std::sync::Arc::clone(program),
                });
            }
        }
        for (target, source) in [
            (
                &mut settings.lumen_reflection_quality,
                self.lumen_reflection_quality,
            ),
            (&mut settings.lumen_scene_detail, self.lumen_scene_detail),
            (
                &mut settings.lumen_scene_view_distance,
                self.lumen_scene_view_distance,
            ),
            (
                &mut settings.lumen_diffuse_color_boost,
                self.lumen_diffuse_color_boost,
            ),
            (
                &mut settings.lumen_scene_lighting_quality,
                self.lumen_scene_lighting_quality,
            ),
            (
                &mut settings.lumen_scene_lighting_update_speed,
                self.lumen_scene_lighting_update_speed,
            ),
            (
                &mut settings.lumen_max_trace_distance,
                self.lumen_max_trace_distance,
            ),
            (
                &mut settings.lumen_skylight_leaking,
                self.lumen_skylight_leaking,
            ),
            (
                &mut settings.lumen_full_skylight_leaking_distance,
                self.lumen_full_skylight_leaking_distance,
            ),
            (
                &mut settings.lumen_final_gather_quality,
                self.lumen_final_gather_quality,
            ),
            (
                &mut settings.lumen_ambient_occlusion_intensity,
                self.lumen_ambient_occlusion_intensity,
            ),
            (
                &mut settings.lumen_final_gather_lighting_update_speed,
                self.lumen_final_gather_lighting_update_speed,
            ),
            (
                &mut settings.lumen_max_roughness_to_trace_reflections,
                self.lumen_max_roughness_to_trace_reflections,
            ),
            (
                &mut settings.screen_space_reflection_intensity,
                self.screen_space_reflection_intensity,
            ),
            (
                &mut settings.screen_space_reflection_max_roughness,
                self.screen_space_reflection_max_roughness,
            ),
            (
                &mut settings.screen_space_reflection_quality,
                self.screen_space_reflection_quality,
            ),
            (&mut settings.film_slope, self.film_slope),
            (&mut settings.film_toe, self.film_toe),
            (&mut settings.film_shoulder, self.film_shoulder),
            (&mut settings.film_black_clip, self.film_black_clip),
            (&mut settings.film_white_clip, self.film_white_clip),
            (
                &mut settings.auto_exposure_low_percent,
                self.auto_exposure_low_percent,
            ),
            (
                &mut settings.auto_exposure_high_percent,
                self.auto_exposure_high_percent,
            ),
            (
                &mut settings.auto_exposure_min_brightness,
                self.auto_exposure_min_brightness,
            ),
            (
                &mut settings.auto_exposure_max_brightness,
                self.auto_exposure_max_brightness,
            ),
            (
                &mut settings.auto_exposure_speed_up,
                self.auto_exposure_speed_up,
            ),
            (
                &mut settings.auto_exposure_speed_down,
                self.auto_exposure_speed_down,
            ),
            (&mut settings.histogram_log_min, self.histogram_log_min),
            (&mut settings.histogram_log_max, self.histogram_log_max),
            (&mut settings.auto_exposure_bias, self.auto_exposure_bias),
            (
                &mut settings.camera_shutter_speed,
                self.camera_shutter_speed,
            ),
            (&mut settings.camera_iso, self.camera_iso),
            (
                &mut settings.depth_of_field_fstop,
                self.depth_of_field_fstop,
            ),
            (&mut settings.bloom_intensity, self.bloom_intensity),
            (
                &mut settings.bloom_gaussian_intensity,
                self.bloom_gaussian_intensity,
            ),
            (&mut settings.bloom_threshold, self.bloom_threshold),
            (&mut settings.bloom_size_scale, self.bloom_size_scale),
            (
                &mut settings.bloom_dirt_mask_intensity,
                self.bloom_dirt_mask_intensity,
            ),
            (&mut settings.white_temp, self.white_temp),
            (&mut settings.white_tint, self.white_tint),
            (
                &mut settings.color_grading_intensity,
                self.color_grading_intensity,
            ),
            (
                &mut settings.scene_fringe_intensity,
                self.scene_fringe_intensity,
            ),
            (
                &mut settings.chromatic_aberration_start_offset,
                self.chromatic_aberration_start_offset,
            ),
            (&mut settings.vignette_intensity, self.vignette_intensity),
            (&mut settings.blue_correction, self.blue_correction),
            (&mut settings.tone_curve_amount, self.tone_curve_amount),
            (
                &mut settings.color_correction_shadows_max,
                self.color_correction_shadows_max,
            ),
            (
                &mut settings.color_correction_highlights_min,
                self.color_correction_highlights_min,
            ),
            (
                &mut settings.color_correction_highlights_max,
                self.color_correction_highlights_max,
            ),
            (&mut settings.expand_gamut, self.expand_gamut),
            (
                &mut settings.lens_flare_intensity,
                self.lens_flare_intensity,
            ),
            (
                &mut settings.lens_flare_bokeh_size,
                self.lens_flare_bokeh_size,
            ),
            (
                &mut settings.lens_flare_threshold,
                self.lens_flare_threshold,
            ),
            (&mut settings.motion_blur_amount, self.motion_blur_amount),
            (&mut settings.motion_blur_max, self.motion_blur_max),
            (
                &mut settings.motion_blur_per_object_size,
                self.motion_blur_per_object_size,
            ),
        ] {
            if let Some(value) = source {
                *target += (value - *target) * weight;
            }
        }
        if let Some(tint) = self.lumen_skylight_leaking_tint {
            for (target, value) in settings.lumen_skylight_leaking_tint.iter_mut().zip(tint) {
                *target += (value - *target) * weight;
            }
        }
        for (target, source) in [
            (&mut settings.scene_color_tint, self.scene_color_tint),
            (
                &mut settings.bloom_dirt_mask_tint,
                self.bloom_dirt_mask_tint,
            ),
            (&mut settings.lens_flare_tint, self.lens_flare_tint),
        ] {
            if let Some(tint) = source {
                for (channel, value) in target.iter_mut().zip(tint) {
                    *channel += (value - *channel) * weight;
                }
            }
        }
        if let Some(tints) = self.lens_flare_tints {
            for (dst_row, src_row) in settings.lens_flare_tints.iter_mut().zip(tints) {
                for (channel, value) in dst_row.iter_mut().zip(src_row) {
                    *channel += (value - *channel) * weight;
                }
            }
        }
        for i in 0..6 {
            if let Some(size) = self.bloom_sizes[i] {
                settings.bloom_sizes[i] += (size - settings.bloom_sizes[i]) * weight;
            }
            if let Some(tint) = self.bloom_tints[i] {
                for (channel, value) in settings.bloom_tints[i].iter_mut().zip(tint) {
                    *channel += (value - *channel) * weight;
                }
            }
        }
    }

    /// Replace an active post-process texture reference when overridden by a volume or lens.
    fn blend_texture_override(
        override_tex: &Option<EPostProcessTextureOverride>,
        target: &mut Option<FPostProcessTexture2D>,
    ) {
        match override_tex {
            Some(EPostProcessTextureOverride::Clear) => *target = None,
            Some(EPostProcessTextureOverride::Loaded(texture)) => *target = Some(texture.clone()),
            _ => {}
        }
    }
}
