use super::global::FGlobalShader;
use std::{fs, path::Path};

/// Material copies and lighting history use the same rectangle vertex shader.
pub struct FCardCaptureShaders {
    pub rectangles: Vec<u8>,
    pub material_resample: Vec<u8>,
    pub compress: [Vec<u8>; 3],
    pub clear_compressed: [Vec<u8>; 3],
    pub dump_texture: Vec<u8>,
    pub materials: [Vec<u8>; 4],
    pub resample: Vec<u8>,
    pub wave32: Vec<u8>,
    pub wave64: Vec<u8>,
    pub publish: Vec<u8>,
}

impl FCardCaptureShaders {
    /// Keep the lookup keyed by the selected permutation instead of opaque shader indices.
    fn load(load: impl Fn(FGlobalShader) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let load_layers = |stages: [FGlobalShader; 3]| -> Result<[Vec<u8>; 3], String> {
            let [albedo, normal, emissive] = stages;
            Ok([
                load(albedo).map_err(|e| format!("Load BC7 albedo: {e}"))?,
                load(normal).map_err(|e| format!("Load BC5 normal: {e}"))?,
                load(emissive).map_err(|e| format!("Load BC6H emissive: {e}"))?,
            ])
        };
        let [depth, albedo, normal, emission] = FGlobalShader::lumen_card_copy();
        let [resample, wave32, wave64, publish] = FGlobalShader::lumen_card_history();
        Ok(Self {
            rectangles: load(FGlobalShader::rasterize_to_rects())
                .map_err(|e| format!("Load rectangle vertex shader: {e}"))?,
            compress: load_layers(FGlobalShader::lumen_card_compression())
                .map_err(|e| format!("Read surface encoders: {e}"))?,
            clear_compressed: load_layers(FGlobalShader::clear_compressed_atlas())
                .map_err(|e| format!("Read compressed clear shaders: {e}"))?,
            dump_texture: load(FGlobalShader::dump_texture_float())
                .map_err(|e| format!("Read capture staging shader: {e}"))?,
            material_resample: load(FGlobalShader::lumen_card_resample())
                .map_err(|e| format!("Load shared card material resampling: {e}"))?,
            materials: [
                load(depth).map_err(|e| format!("Load card depth copy: {e}"))?,
                load(albedo).map_err(|e| format!("Load card albedo copy: {e}"))?,
                load(normal).map_err(|e| format!("Load card normal copy: {e}"))?,
                load(emission).map_err(|e| format!("Load card emission copy: {e}"))?,
            ],
            resample: load(resample).map_err(|e| format!("Load lighting history resample: {e}"))?,
            wave32: load(wave32).map_err(|e| format!("Load wave32 lighting resample: {e}"))?,
            wave64: load(wave64).map_err(|e| format!("Load wave64 lighting resample: {e}"))?,
            publish: load(publish).map_err(|e| format!("Load lighting history copy: {e}"))?,
        })
    }

    /// Prefer wave64, then wave32, then the full group shared-memory reduction.
    pub fn history_kernel(&self, lanes: Option<std::ops::RangeInclusive<u32>>) -> &[u8] {
        match lanes {
            Some(range) if range.contains(&64) => &self.wave64,
            Some(range) if range.contains(&32) => &self.wave32,
            _ => &self.resample,
        }
    }
}

pub struct FFXAAShaderMap {
    pub editor_arrow: Vec<u8>,
    pub populate_depth: Vec<u8>,
    pub resolve_editor_depth: Vec<u8>,
    pub upscale: Vec<u8>,
    pub vertex: Vec<u8>,
    pub pixel: Vec<Vec<u8>>,
}

pub struct FShaderMap {
    pub authoring_overlay: Vec<u8>,
    pub compose_display: [Vec<u8>; 2],
    pub fxaa: Option<FFXAAShaderMap>,
    pub vertex: Vec<u8>,
    pub pixel: Vec<u8>,
    pub filter: Vec<u8>,
    pub probes: Vec<u8>,
    pub compute: Vec<u8>,
    pub deferred: Vec<u8>,
    pub sky_view_lut: Option<Vec<u8>>,
    pub atmosphere_luts: Option<[Vec<u8>; 2]>,
    pub deferred_filter: Vec<u8>,
    pub deferred_probes: Vec<u8>,
    pub radiance_cache: Vec<u8>,
    pub gather_temporal: Vec<u8>,
    pub gather_history_fix: Vec<u8>,
    pub inline_radiance_cache: Vec<u8>,
    pub radiosity: Option<[Vec<u8>; 8]>,
    pub card_direct_lighting: Option<[Vec<u8>; 2]>,
    pub inline_probes: Vec<u8>,
    pub inline_reflections: Vec<u8>,
    pub hzb: Vec<u8>,
    pub fog_material: Vec<u8>,
    pub fog_light: Vec<u8>,
    pub fog_integrate: Vec<u8>,
    pub height_fog: Vec<u8>,
    pub bloom: Vec<u8>,
    pub scene_half_res: Vec<u8>,
    pub histogram_clear: Vec<u8>,
    pub histogram: Vec<u8>,
    pub histogram_convert: Vec<u8>,
    pub eye_adaptation: Vec<u8>,
    pub combine_luts: Vec<u8>,
    pub tonemap: Vec<u8>,
    pub ambient_cubemap_composite: Vec<u8>,
    pub motion_blur_apply: Vec<u8>,
    pub lens_flare_downsample: Vec<u8>,
    pub lens_flare_blur_vertex: Vec<u8>,
    pub lens_flare_blur_pixel: Vec<u8>,
    pub lens_flare_composite_vertex: Vec<u8>,
    pub lens_flare_composite_pixel: Vec<u8>,
    pub post_process_material_composite: Vec<u8>,
    pub reflections: Vec<u8>,
    pub reflection_world: Vec<u8>,
    pub surface_feedback: Option<[Vec<u8>; 3]>,
    pub reflection_resolve: Vec<u8>,
    pub screen_trace_history: Vec<u8>,
    pub reflection_temporal: Vec<u8>,
    pub reflection_filter: Vec<u8>,
    pub diffuse_indirect_composite: Vec<u8>,
    pub clear_structured: Option<[Vec<u8>; 2]>,
    pub card_copy: Option<FCardCaptureShaders>,
    pub color_mask: Option<Vec<u8>>,
    pub masked: Option<Vec<u8>>,
    pub particle_fade: Option<Vec<u8>>,
    pub hit_proxy: Option<[Vec<u8>; 2]>,
    pub copy_texture_2d: Option<Vec<u8>>,
    pub visibility_clear: Option<Vec<u8>>,
}

impl FShaderMap {
    /// Load the matching DXIL vertex and pixel objects.
    pub fn load(root: &Path) -> Result<Self, String> {
        let [vs, ps, probes, filter, cs] = FGlobalShader::scene();
        let load = |s: FGlobalShader| {
            let path = s.output(root);
            let bytes =
                fs::read(&path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
            if !bytes.starts_with(b"DXBC") {
                return Err(format!("Invalid DXIL container {}", path.display()));
            }
            Ok(bytes)
        };
        let visibility_clear = FGlobalShader::external_root()
            .map(|_| load(FGlobalShader::visibility_clear()))
            .transpose()
            .map_err(|e| format!("Visibility clear shader failed: {e}"))?;
        let vs = if visibility_clear.is_some() {
            FGlobalShader::wide_resolve_vertex()
        } else {
            vs
        };
        Ok(Self {
            authoring_overlay: load(FGlobalShader::authoring_overlay())
                .map_err(|e| format!("Load authoring overlay: {e}"))?,
            compose_display: [
                load(FGlobalShader::compose_display(false))
                    .map_err(|e| format!("Load display composition: {e}"))?,
                load(FGlobalShader::compose_display(true))
                    .map_err(|e| format!("Load FXAA composition: {e}"))?,
            ],
            fxaa: if visibility_clear.is_some() {
                let pixel = FGlobalShader::fxaa()
                    .into_iter()
                    .enumerate()
                    .map(|(level, s)| {
                        load(s).map_err(|e| format!("Load FXAA quality {level}: {e}"))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("Load FXAA permutations: {e}"))?;
                Some(FFXAAShaderMap {
                    editor_arrow: load(FGlobalShader::editor_arrow())
                        .map_err(|e| format!("Load arrow shading: {e}"))?,
                    populate_depth: load(FGlobalShader::populate_depth())
                        .map_err(|e| format!("Load editor depth population: {e}"))?,
                    resolve_editor_depth: load(FGlobalShader::resolve_editor_depth())
                        .map_err(|e| format!("Load editor depth resolve: {e}"))?,
                    upscale: load(FGlobalShader::upscale())
                        .map_err(|e| format!("Load spatial upscale pass: {e}"))?,
                    vertex: load(FGlobalShader::fxaa_vertex())
                        .map_err(|e| format!("Load FXAA vertex: {e}"))?,
                    pixel,
                })
            } else {
                None
            },
            fog_material: load(FGlobalShader::fog_material())
                .map_err(|e| format!("Load VolumetricFogMaterialSetupCS: {e}"))?,
            fog_light: load(FGlobalShader::fog_light())
                .map_err(|e| format!("Load VolumetricFogLightScatteringCS: {e}"))?,
            fog_integrate: load(FGlobalShader::fog_integrate())
                .map_err(|e| format!("Load VolumetricFogFinalIntegrationCS: {e}"))?,
            height_fog: load(FGlobalShader::height_fog())
                .map_err(|e| format!("Load HeightFogCS: {e}"))?,
            bloom: load(FGlobalShader::bloom()).map_err(|e| format!("Load BloomCS: {e}"))?,
            scene_half_res: load(FGlobalShader::scene_half_res())
                .map_err(|e| format!("Half-resolution shader: {e}"))?,
            histogram_clear: load(FGlobalShader::histogram_clear())
                .map_err(|e| format!("Histogram clear shader: {e}"))?,
            histogram: load(FGlobalShader::histogram())
                .map_err(|e| format!("HistogramCS shader: {e}"))?,
            histogram_convert: load(FGlobalShader::histogram_convert())
                .map_err(|e| format!("Histogram conversion: {e}"))?,
            eye_adaptation: load(FGlobalShader::eye_adaptation())
                .map_err(|e| format!("EyeAdaptationCS shader: {e}"))?,
            combine_luts: load(FGlobalShader::combine_luts())
                .map_err(|e| format!("Combine LUT shader: {e}"))?,
            tonemap: load(FGlobalShader::tonemap())
                .map_err(|e| format!("TonemapCS shader: {e}"))?,
            ambient_cubemap_composite: load(FGlobalShader::ambient_cubemap_composite())
                .map_err(|e| format!("AmbientCubemapCompositeCS shader: {e}"))?,
            motion_blur_apply: load(FGlobalShader::motion_blur_apply())
                .map_err(|e| format!("MotionBlurCS shader: {e}"))?,
            lens_flare_downsample: load(FGlobalShader::lens_flare_downsample())
                .map_err(|e| format!("LensFlareDownsampleCS shader: {e}"))?,
            lens_flare_blur_vertex: load(FGlobalShader::lens_flare_blur_vertex())
                .map_err(|e| format!("LensFlareBlurVS shader: {e}"))?,
            lens_flare_blur_pixel: load(FGlobalShader::lens_flare_blur_pixel())
                .map_err(|e| format!("LensFlareBlurPS shader: {e}"))?,
            lens_flare_composite_vertex: load(FGlobalShader::lens_flare_composite_vertex())
                .map_err(|e| format!("LensFlareCompositeVS shader: {e}"))?,
            lens_flare_composite_pixel: load(FGlobalShader::lens_flare_composite_pixel())
                .map_err(|e| format!("LensFlareCompositePS shader: {e}"))?,
            post_process_material_composite: load(FGlobalShader::post_process_material_composite())
                .map_err(|e| format!("ComposePostProcessMaterialCS shader: {e}"))?,
            screen_trace_history: load(FGlobalShader::screen_trace_history())
                .map_err(|e| format!("Load screen history shader: {e}"))?,
            reflection_temporal: load(FGlobalShader::reflection_temporal())
                .map_err(|e| format!("Load reflection temporal shader: {e}"))?,
            diffuse_indirect_composite: load(FGlobalShader::diffuse_indirect_composite())
                .map_err(|e| format!("Indirect composite shader: {e}"))?,
            reflection_filter: load(FGlobalShader::reflection_filter())
                .map_err(|e| format!("Reflection bilateral shader: {e}"))?,
            surface_feedback: FGlobalShader::external_root()
                .map(|_| -> Result<_, String> {
                    let [clear, build, compact] = FGlobalShader::surface_feedback();
                    Ok([
                        load(clear).map_err(|e| format!("Load feedback clear: {e}"))?,
                        load(build).map_err(|e| format!("Load feedback hash: {e}"))?,
                        load(compact).map_err(|e| format!("Load feedback compaction: {e}"))?,
                    ])
                })
                .transpose()
                .map_err(|e| format!("Load surface feedback kernels: {e}"))?,
            reflection_world: load(FGlobalShader::reflection_world())
                .map_err(|e| format!("Reflection scene shader: {e}"))?,
            reflection_resolve: load(FGlobalShader::reflection_resolve())
                .map_err(|e| format!("Reflection resolve shader: {e}"))?,
            reflections: load(FGlobalShader::reflections())
                .map_err(|e| format!("Reflection tracing shader: {e}"))?,
            hzb: load(FGlobalShader::hzb()).map_err(|e| format!("Hierarchy shader: {e}"))?,
            gather_temporal: load(FGlobalShader::gather_temporal())
                .map_err(|e| format!("Load gather temporal shader: {e}"))?,
            gather_history_fix: load(FGlobalShader::gather_history_fix())
                .map_err(|e| format!("Load history fix shader: {e}"))?,
            radiance_cache: load(FGlobalShader::radiance_cache())
                .map_err(|e| format!("Load radiance cache: {e}"))?,
            radiosity: FGlobalShader::external_root()
                .map(|_| {
                    let [trace, filter, convert, integrate, clear, cull, arguments] =
                        FGlobalShader::radiosity().map(load);
                    Ok::<_, String>([
                        trace.map_err(|e| format!("Load radiosity trace: {e}"))?,
                        filter.map_err(|e| format!("Load radiosity filter: {e}"))?,
                        convert.map_err(|e| format!("Load radiosity SH conversion: {e}"))?,
                        integrate.map_err(|e| format!("Load radiosity integration: {e}"))?,
                        clear.map_err(|e| format!("Clear tile counter: {e}"))?,
                        cull.map_err(|e| format!("Build radiosity tiles: {e}"))?,
                        arguments.map_err(|e| format!("Create indirect dispatch: {e}"))?,
                        load(FGlobalShader::radiosity_without_history())
                            .map_err(|e| format!("Load store-only radiosity integration: {e}"))?,
                    ])
                })
                .transpose()
                .map_err(|e| format!("Load Lumen scene shaders: {e}"))?,
            card_direct_lighting: FGlobalShader::external_root()
                .map(|_| -> Result<_, String> {
                    Ok([
                        load(FGlobalShader::lumen_card_direct_lighting())
                            .map_err(|e| format!("Load light tile pipeline: {e}"))?,
                        load(FGlobalShader::lumen_card_shadow_mask())
                            .map_err(|e| format!("Load attenuation mask pipeline: {e}"))?,
                    ])
                })
                .transpose()
                .map_err(|e| format!("Load card direct lighting: {e}"))?,
            inline_radiance_cache: load(FGlobalShader::radiance_cache().inline_rays())
                .map_err(|e| format!("Load inline radiance cache: {e}"))?,
            inline_probes: load(FGlobalShader::deferred_probes().inline_rays())
                .map_err(|e| format!("Inline probe shader: {e}"))?,
            inline_reflections: load(FGlobalShader::reflection_world().inline_rays())
                .map_err(|e| format!("Inline reflection shader: {e}"))?,
            deferred_filter: load(FGlobalShader::deferred_filter())
                .map_err(|e| format!("Deferred probe filter shader failed: {e}"))?,
            deferred_probes: load(FGlobalShader::deferred_probes())
                .map_err(|e| format!("Deferred probe shader: {e}"))?,
            atmosphere_luts: FGlobalShader::external_root()
                .map(|_| -> Result<_, String> {
                    let transmittance = load(FGlobalShader::transmittance_lut())
                        .map_err(|e| format!("Load transmittance LUT: {e}"))?;
                    let multiple = load(FGlobalShader::multi_scattered_luminance_lut())
                        .map_err(|e| format!("Load multiple scattering LUT: {e}"))?;
                    Ok([transmittance, multiple])
                })
                .transpose()
                .map_err(|e| format!("Load atmosphere shaders: {e}"))?,
            sky_view_lut: FGlobalShader::external_root()
                .map(|_| load(FGlobalShader::sky_view_lut()))
                .transpose()
                .map_err(|e| format!("Load sky view shader: {e}"))?,
            deferred: load(FGlobalShader::deferred())
                .map_err(|e| format!("Deferred lighting shader: {e}"))?,
            clear_structured: FGlobalShader::external_root()
                .map(|_| -> Result<_, String> {
                    Ok([
                        load(FGlobalShader::clear_structured())
                            .map_err(|e| format!("ClearCS uint: {e}"))?,
                        load(FGlobalShader::clear_structured_uint4())
                            .map_err(|e| format!("ClearCS uint4: {e}"))?,
                    ])
                })
                .transpose()
                .map_err(|e| format!("Structured clear shader: {e}"))?,
            particle_fade: FGlobalShader::external_root()
                .map(|_| load(FGlobalShader::particle_depth_fade()))
                .transpose()
                .map_err(|e| format!("Particle depth shader: {e}"))?,
            masked: FGlobalShader::external_root()
                .map(|_| load(FGlobalShader::simple_element_masked()))
                .transpose()
                .map_err(|e| format!("Masked geometry shader: {e}"))?,
            card_copy: FGlobalShader::external_root()
                .map(|_| FCardCaptureShaders::load(load))
                .transpose()
                .map_err(|e| format!("Load Lumen page shaders: {e}"))?,
            color_mask: FGlobalShader::external_root()
                .map(|_| load(FGlobalShader::simple_element_color_mask()))
                .transpose()
                .map_err(|e| format!("Texture channel shader: {e}"))?,
            hit_proxy: FGlobalShader::external_root()
                .map(|_| -> Result<_, String> {
                    Ok([
                        load(FGlobalShader::simple_element_vertex())
                            .map_err(|e| format!("Simple element vertex: {e}"))?,
                        load(FGlobalShader::simple_element_hit_proxy())
                            .map_err(|e| format!("Hit proxy pixel: {e}"))?,
                    ])
                })
                .transpose()
                .map_err(|e| format!("Hit proxy stages: {e}"))?,
            copy_texture_2d: FGlobalShader::external_root()
                .map(|_| load(FGlobalShader::copy_texture_2d()))
                .transpose()
                .map_err(|e| format!("Texture copy shader failed: {e}"))?,
            visibility_clear,
            vertex: load(vs).map_err(|e| format!("Vertex shader failed: {e}"))?,
            filter: load(filter).map_err(|e| format!("Spatial filter shader failed: {e}"))?,
            probes: load(probes).map_err(|e| format!("Probe shader failed: {e}"))?,
            compute: load(cs).map_err(|e| format!("Scene compute shader failed: {e}"))?,
            pixel: load(ps).map_err(|e| format!("Pixel shader failed: {e}"))?,
        })
    }
}
