use std::path::{Path, PathBuf};

pub struct FGlobalShader {
    pub defines: &'static [&'static str],
    pub source: &'static str,
    pub entry: &'static str,
    pub profile: &'static str,
}

impl FGlobalShader {
    /// Compile a separate SM 6.5 permutation for Tier 1.1 inline queries.
    pub fn inline_rays(self) -> Self {
        Self {
            profile: "cs_6_5",
            defines: &["-DUE_INLINE_RAY_TRACING=1"],
            ..self
        }
    }

    /// Dispatch deferred lighting from the hardware material attachments.
    pub fn deferred() -> Self {
        Self {
            source: "/Engine/Private/DeferredLightPixelShaders.usf",
            entry: "DeferredLightingCS",
            profile: "cs_6_0",
            defines: &[],
        }
    }

    /// Compile extinction without sampling the other atmospheric tables.
    pub fn transmittance_lut() -> Self {
        Self {
            entry: "RenderTransmittanceLutCS",
            defines: &["-DTRANSMITTANCE_PASS=1"],
            ..Self::deferred()
        }
    }

    /// Bind transmittance as the only optical input to the multiple-scattering permutation.
    pub fn multi_scattered_luminance_lut() -> Self {
        Self {
            entry: "RenderMultiScatteredLuminanceLutCS",
            defines: &["-DMULTISCATT_PASS=1"],
            ..Self::deferred()
        }
    }

    /// Build the view-dependent sky table independently from reflection captures.
    pub fn sky_view_lut() -> Self {
        Self {
            entry: "RenderSkyViewLutCS",
            ..Self::deferred()
        }
    }

    /// Evaluate scattering coefficients across the view volume.
    pub fn fog_material() -> Self {
        Self {
            entry: "VolumetricFogMaterialSetupCS",
            ..Self::deferred()
        }
    }

    /// Inject shadowed lights into the volume.
    pub fn fog_light() -> Self {
        Self {
            entry: "VolumetricFogLightScatteringCS",
            ..Self::deferred()
        }
    }

    /// Integrate transmission along the view direction.
    pub fn fog_integrate() -> Self {
        Self {
            entry: "VolumetricFogFinalIntegrationCS",
            ..Self::deferred()
        }
    }

    /// Composite analytical and volumetric fog into HDR lighting.
    pub fn height_fog() -> Self {
        Self {
            entry: "HeightFogCS",
            ..Self::deferred()
        }
    }

    /// Filter one level of the pre-exposed Gaussian bloom chain.
    pub fn bloom() -> Self {
        Self {
            entry: "BloomCS",
            ..Self::deferred()
        }
    }

    /// Composite an active HDR ambient cubemap additively onto deferred scene color.
    pub fn ambient_cubemap_composite() -> Self {
        Self {
            entry: "AmbientCubemapCompositeCS",
            ..Self::deferred()
        }
    }

    /// Downsample half-resolution pre-exposed scene color into a quarter flare buffer.
    pub fn lens_flare_downsample() -> Self {
        Self {
            entry: "LensFlareDownsampleCS",
            ..Self::deferred()
        }
    }

    /// Apply depth-aware camera-motion blur to scene-linear HDR lighting.
    pub fn motion_blur_apply() -> Self {
        Self {
            entry: "MotionBlurCS",
            ..Self::deferred()
        }
    }

    /// Emit instanced thresholded bokeh quads for additive lens flare splatting.
    pub fn lens_flare_blur_vertex() -> Self {
        Self {
            source: "/Engine/Private/PostProcessLensFlares.usf",
            entry: "LensFlareBlurVS",
            profile: "vs_6_0",
            defines: &["-DLENS_FLARE_GRAPHICS=1"],
        }
    }

    /// Multiply each splatted flare quad by the authored bokeh shape texture.
    pub fn lens_flare_blur_pixel() -> Self {
        Self {
            source: "/Engine/Private/PostProcessLensFlares.usf",
            entry: "LensFlareBlurPS",
            profile: "ps_6_0",
            defines: &["-DLENS_FLARE_GRAPHICS=1"],
        }
    }

    /// Transform centered scaled burst quads for multi-layer lens flare composition.
    pub fn lens_flare_composite_vertex() -> Self {
        Self {
            source: "/Engine/Private/PostProcessLensFlares.usf",
            entry: "LensFlareCompositeVS",
            profile: "vs_6_0",
            defines: &["-DLENS_FLARE_GRAPHICS=1"],
        }
    }

    /// Tint and radially mask each reflected burst layer onto the flare render target.
    pub fn lens_flare_composite_pixel() -> Self {
        Self {
            source: "/Engine/Private/PostProcessLensFlares.usf",
            entry: "LensFlareCompositePS",
            profile: "ps_6_0",
            defines: &["-DLENS_FLARE_GRAPHICS=1"],
        }
    }

    /// Blend rendered post-process material output back into scene-linear HDR by weight.
    pub fn post_process_material_composite() -> Self {
        Self {
            source: "/Engine/Private/PostProcessMaterialShaders.usf",
            entry: "ComposePostProcessMaterialCS",
            profile: "cs_6_0",
            defines: &["-DPOST_PROCESS_COMPOSITE=1"],
        }
    }

    /// Downsample HDR scene color into the packed half-resolution post-process input.
    pub fn scene_half_res() -> Self {
        Self {
            entry: "SceneColorHalfResCS",
            ..Self::deferred()
        }
    }

    /// Clear both words of every histogram counter before atomic accumulation.
    pub fn histogram_clear() -> Self {
        Self {
            entry: "HistogramClearCS",
            ..Self::deferred()
        }
    }

    /// Bind the HistogramCS kernel to the deferred scene resources.
    pub fn histogram() -> Self {
        Self {
            entry: "HistogramCS",
            ..Self::deferred()
        }
    }

    /// Reduce per-tile fixed-point counts into the weighted metering texture.
    pub fn histogram_convert() -> Self {
        Self {
            entry: "HistogramConvertCS",
            ..Self::deferred()
        }
    }

    /// Bind the EyeAdaptationCS kernel to the deferred scene resources.
    pub fn eye_adaptation() -> Self {
        Self {
            entry: "EyeAdaptationCS",
            ..Self::deferred()
        }
    }

    /// Build the Filmic volume using the deferred scene signature.
    pub fn combine_luts() -> Self {
        Self {
            entry: "CombineLUTsCS",
            defines: &["-DUE_FILMIC_LUT=1"],
            ..Self::deferred()
        }
    }

    /// Seed the multisampled editor attachment from opaque scene depth.
    pub fn populate_depth() -> Self {
        Self {
            source: "/Engine/Private/PostProcessCompositePrimitives.usf",
            entry: "MainPopulateSceneDepthPS",
            profile: "ps_6_0",
            defines: &[],
        }
    }

    /// Resolve closest multisampled editor primitive depth for overlay sprite occlusion.
    pub fn resolve_editor_depth() -> Self {
        Self {
            source: "/Engine/Private/PostProcessCompositePrimitives.usf",
            entry: "ResolveEditorDepthPS",
            profile: "ps_6_0",
            defines: &["-DUE_RESOLVE_EDITOR_DEPTH=1"],
        }
    }
    /// Compile the screen pass over the active view rectangle.
    pub fn upscale() -> Self {
        Self {
            source: "/Engine/Private/PostProcessUpscale.usf",
            entry: "UpscalePS",
            profile: "ps_6_0",
            defines: &[],
        }
    }
    /// Build a premultiplied authoring layer before display-space composition.
    pub fn authoring_overlay() -> Self {
        Self {
            entry: "ComposePrimitivesToOverlayCS",
            ..Self::deferred()
        }
    }
    /// Select the independent display-overlay kernel after filtering.
    pub fn compose_display(filtered: bool) -> Self {
        Self {
            entry: "ComposeEditorDisplayCS",
            defines: if filtered {
                &["-DUE_FILTERED_DISPLAY=1"]
            } else {
                &[]
            },
            ..Self::deferred()
        }
    }

    /// Resolve a full-screen triangle for the FXAA pixel pipeline.
    pub fn fxaa_vertex() -> Self {
        Self {
            source: "/Engine/Private/FXAAShader.usf",
            entry: "FxaaVS",
            profile: "vs_6_0",
            defines: &["-DUE_FXAA_VERTEX=1"],
        }
    }

    /// Register the desktop quality permutations in increasing quality order.
    pub fn fxaa() -> [Self; 6] {
        const LEVELS: [&[&str]; 6] = [
            &["-DFXAA_PRESET=0"],
            &["-DFXAA_PRESET=1"],
            &["-DFXAA_PRESET=2"],
            &["-DFXAA_PRESET=3"],
            &["-DFXAA_PRESET=4"],
            &["-DFXAA_PRESET=5"],
        ];
        LEVELS.map(|defines| Self {
            source: "/Engine/Private/FXAAShader.usf",
            entry: "FxaaPS",
            profile: "ps_6_0",
            defines,
        })
    }
    /// Bind the TonemapCS kernel to the deferred scene resources.
    pub fn tonemap() -> Self {
        Self {
            entry: "TonemapCS",
            defines: &["-DUE_FILMIC_LUT=1"],
            ..Self::deferred()
        }
    }

    /// Resolve screen reflections against the current frame's linear lighting.
    pub fn reflections() -> Self {
        Self {
            entry: "LumenReflectionTracingCS",
            ..Self::deferred()
        }
    }

    /// Select mounted feedback kernels that share the reflection trace UAV.
    pub fn surface_feedback() -> [Self; 3] {
        [
            "ClearFeedbackHashTableCS",
            "BuildFeedbackHashTableCS",
            "CompactFeedbackHashTableCS",
        ]
        .map(|entry| Self {
            entry,
            ..Self::deferred()
        })
    }

    /// Continue compacted reflection rays outside the view.
    pub fn reflection_world() -> Self {
        Self {
            entry: "LumenReflectionTraceWorldCS",
            ..Self::deferred()
        }
    }

    /// Reconstruct irradiance from independently traced reflection samples.
    pub fn reflection_resolve() -> Self {
        Self {
            entry: "LumenReflectionResolveCS",
            ..Self::deferred()
        }
    }

    /// Save opaque lighting for the next frame's screen traces.
    pub fn screen_trace_history() -> Self {
        Self {
            entry: "StoreScreenTraceHistoryCS",
            ..Self::deferred()
        }
    }

    /// Reproject the reflection history and constrain it to the current neighborhood.
    pub fn reflection_temporal() -> Self {
        Self {
            entry: "LumenReflectionDenoiserTemporalCS",
            ..Self::deferred()
        }
    }

    /// Bilaterally filter newly visible reflection samples before compositing.
    pub fn reflection_filter() -> Self {
        Self {
            entry: "LumenReflectionDenoiserSpatialCS",
            ..Self::deferred()
        }
    }

    /// Combine filtered reflections with the deferred light and rough specular planes.
    pub fn diffuse_indirect_composite() -> Self {
        Self {
            entry: "DiffuseIndirectCompositeCS",
            ..Self::deferred()
        }
    }

    /// Reproject the integrated diffuse and rough specular samples.
    pub fn gather_temporal() -> Self {
        Self {
            entry: "ScreenProbeTemporalReprojectionCS",
            ..Self::deferred()
        }
    }

    /// Repair recently disoccluded pixels using a symmetric disk.
    pub fn gather_history_fix() -> Self {
        Self {
            entry: "ScreenProbeHistoryFixCS",
            ..Self::deferred()
        }
    }

    /// Keep the card transport pipelines in dependency order.
    pub fn radiosity() -> [Self; 7] {
        [
            "TraceRadiosityCS",
            "FilterRadiosityCS",
            "ConvertRadiosityCS",
            "IntegrateRadiosityCS",
            "ClearRadiosityTilesCS",
            "BuildRadiosityTilesCS",
            "LumenRadiosityIndirectArgsCS",
        ]
        .map(|entry| Self {
            entry,
            ..Self::deferred().inline_rays()
        })
    }

    /// Compile the store-only permutation for adapters without typed history reads.
    pub fn radiosity_without_history() -> Self {
        Self {
            defines: &["-DUE_INLINE_RAY_TRACING=1", "-DTEMPORAL_ACCUMULATION=0"],
            ..Self::radiosity()[3]
        }
    }

    /// Schedule two attenuation groups for each card light tile.
    pub fn lumen_card_shadow_mask() -> Self {
        Self {
            entry: "LumenSceneDirectLightingShadowMaskFromLightAttenuationCS",
            ..Self::deferred().inline_rays()
        }
    }

    /// Shade mapped surface tiles with hardware visibility queries.
    pub fn lumen_card_direct_lighting() -> Self {
        Self {
            entry: "LumenCardBatchDirectLightingCS",
            ..Self::deferred().inline_rays()
        }
    }

    /// Update sparse world-space lighting probes using the deferred scene bindings.
    pub fn radiance_cache() -> Self {
        Self {
            entry: "UpdateRadianceCacheCS",
            ..Self::deferred()
        }
    }

    /// Build a closest and furthest depth hierarchy from the deferred viewport.
    pub fn hzb() -> Self {
        Self {
            entry: "BuildHZBCS",
            ..Self::deferred()
        }
    }

    /// Filter pre-exposed probe bins using the view's noise sequence.
    pub fn deferred_filter() -> Self {
        Self {
            entry: "SpatialFilterCS",
            ..Self::deferred()
        }
    }

    /// Load screen probe origins from the same hardware depth winners as deferred shading.
    pub fn deferred_probes() -> Self {
        Self {
            entry: "TraceScreenProbesCS",
            ..Self::deferred()
        }
    }

    /// Enumerate the fullscreen scene pass stages.
    pub fn scene() -> [Self; 5] {
        let source = "/Engine/Private/RayTracing/RayTracingDebug.usf";
        [
            Self {
                source,
                defines: &[],
                entry: "MainVS",
                profile: "vs_6_0",
            },
            Self {
                source,
                defines: &[],
                entry: "MainPS",
                profile: "ps_6_0",
            },
            Self {
                source,
                defines: &[],
                entry: "TraceScreenProbesCS",
                profile: "cs_6_0",
            },
            Self {
                source,
                defines: &[],
                entry: "SpatialFilterCS",
                profile: "cs_6_0",
            },
            Self {
                source,
                defines: &[],
                entry: "MainCS",
                profile: "cs_6_0",
            },
        ]
    }

    /// Rasterize card rectangles with independent source and destination coordinates.
    pub fn rasterize_to_rects() -> Self {
        Self {
            source: "/Engine/Private/RenderGraphUtilities.usf",
            entry: "RasterizeToRectsVS",
            profile: "vs_6_0",
            defines: &["-DRECT_UV=1"],
        }
    }

    /// Resample the old page table before publishing either material or lighting tiles.
    pub fn lumen_card_history() -> [Self; 4] {
        let source = "/Engine/Private/Lumen/LumenSceneLighting.usf";
        let resample = |profile, defines| Self {
            source,
            entry: "ResampleLightingHistoryToCardCaptureAtlasCS",
            profile,
            defines,
        };
        [
            resample(
                "cs_6_0",
                &["-DINDIRECT_LIGHTING=1", "-DWAVE_OP_WAVE_SIZE=0"],
            ),
            resample(
                "cs_6_6",
                &["-DINDIRECT_LIGHTING=1", "-DWAVE_OP_WAVE_SIZE=32"],
            ),
            resample(
                "cs_6_6",
                &["-DINDIRECT_LIGHTING=1", "-DWAVE_OP_WAVE_SIZE=64"],
            ),
            Self {
                source,
                entry: "CopyCardCaptureLightingToAtlasPS",
                profile: "ps_6_0",
                defines: &["-DINDIRECT_LIGHTING=1", "-DRESAMPLE=1"],
            },
        ]
    }

    /// Compile the native BC7, BC5 and BC6H material capture permutations.
    pub fn lumen_card_compression() -> [Self; 3] {
        let layers: [&'static [&'static str]; 3] = [
            &[
                "-DSURFACE_LAYER=1",
                "-DCOMPRESS=1",
                "-DCULL_UNDERGROUND_TEXELS=0",
            ],
            &[
                "-DSURFACE_LAYER=2",
                "-DCOMPRESS=1",
                "-DCULL_UNDERGROUND_TEXELS=0",
            ],
            &[
                "-DSURFACE_LAYER=3",
                "-DCOMPRESS=1",
                "-DCULL_UNDERGROUND_TEXELS=0",
            ],
        ];
        layers.map(|defines| Self {
            source: "/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCache.usf",
            entry: "LumenCardCopyPS",
            profile: "ps_6_0",
            defines,
        })
    }

    /// Generate an encoded clear block for each persistent color layer.
    pub fn clear_compressed_atlas() -> [Self; 3] {
        let layers: [&'static [&'static str]; 3] = [
            &["-DSURFACE_LAYER=1", "-DTHREADGROUP_SIZE=8"],
            &["-DSURFACE_LAYER=2", "-DTHREADGROUP_SIZE=8"],
            &["-DSURFACE_LAYER=3", "-DTHREADGROUP_SIZE=8"],
        ];
        layers.map(|defines| Self {
            source: "/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCache.usf",
            entry: "ClearCompressedAtlasCS",
            profile: "cs_6_0",
            defines,
        })
    }

    /// Stage sampled floating-point texture values for offline GPU captures.
    pub fn dump_texture_float() -> Self {
        Self {
            source: "/Engine/Private/Tools/DumpTexture.usf",
            entry: "MainCS",
            profile: "cs_6_0",
            defines: &["-DDIM_TEXTURE_TYPE=0"],
        }
    }

    /// Sample the old physical layers into the current frame's temporary capture rectangles.
    pub fn lumen_card_resample() -> Self {
        Self {
            source: "/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCache.usf",
            entry: "LumenCardResamplePS",
            profile: "ps_6_0",
            defines: &["-DPIXELSHADER=1"],
        }
    }

    /// Select native uncompressed card copies in depth, albedo, normal and emissive order.
    pub fn lumen_card_copy() -> [Self; 4] {
        let permutations: [&'static [&'static str]; 4] = [
            &[
                "-DSURFACE_LAYER=0",
                "-DCOMPRESS=0",
                "-DCULL_UNDERGROUND_TEXELS=0",
            ],
            &[
                "-DSURFACE_LAYER=1",
                "-DCOMPRESS=0",
                "-DCULL_UNDERGROUND_TEXELS=0",
            ],
            &[
                "-DSURFACE_LAYER=2",
                "-DCOMPRESS=0",
                "-DCULL_UNDERGROUND_TEXELS=0",
            ],
            &[
                "-DSURFACE_LAYER=3",
                "-DCOMPRESS=0",
                "-DCULL_UNDERGROUND_TEXELS=0",
            ],
        ];
        permutations.map(|defines| Self {
            defines,
            source: "/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCache.usf",
            entry: "LumenCardCopyPS",
            profile: "ps_6_0",
        })
    }

    /// Select the vertex-id triangle permutation from the mounted wide resolve pass.
    pub fn wide_resolve_vertex() -> Self {
        Self {
            source: "/Engine/Private/WideCustomResolveShaders.usf",
            defines: &[],
            entry: "WideCustomResolveVS",
            profile: "vs_6_0",
        }
    }

    /// Select the bounded structured uint permutation of the engine clear pass.
    pub fn clear_structured() -> Self {
        Self {
            source: "/Engine/Private/ClearReplacementShaders.usf",
            defines: &["-DVALUE_TYPE=uint"],
            entry: "ClearCS",
            profile: "cs_6_0",
        }
    }

    /// Select four independently writable uint channels per structured element.
    pub fn clear_structured_uint4() -> Self {
        Self {
            defines: &["-DVALUE_TYPE=uint4"],
            ..Self::clear_structured()
        }
    }

    /// Request the floating-point permutation of the upstream visibility clear.
    pub fn visibility_clear() -> Self {
        Self {
            source: "/Engine/Private/HairStrands/HairStrandsVisibilityClearPS.usf",
            defines: &["-DPERMUTATION_OUTPUT_FORMAT=2"],
            entry: "ClearPS",
            profile: "ps_6_0",
        }
    }

    /// Compile the non-stereo vertex factory used by editor simple elements.
    pub fn simple_element_vertex() -> Self {
        Self {
            source: "/Engine/Private/SimpleElementVertexShader.usf",
            defines: &[
                "-DENABLE_LWC=0",
                "-DINSTANCED_STEREO=0",
                "-DMOBILE_MULTI_VIEW=0",
                "-Zpr",
            ],
            entry: "Main",
            profile: "vs_6_0",
        }
    }

    /// Resolve texture coverage and the interpolated hit proxy identifier.
    pub fn simple_element_hit_proxy() -> Self {
        Self {
            source: "/Engine/Private/SimpleElementHitProxyPixelShader.usf",
            defines: &[
                "-DFEATURE_LEVEL=6",
                "-DFEATURE_LEVEL_SM4=4",
                "-DTS_VECTOR4=float4",
                "-DTS_TEXTURE2D=Texture2D",
                "-DUSE_FORCE_TEXTURE_MIP=0",
            ],
            entry: "Main",
            profile: "ps_6_0",
        }
    }

    /// Compile the color pass separately from integer hit-proxy rendering.
    pub fn editor_arrow() -> Self {
        Self {
            entry: "EditorArrowPS",
            ..Self::simple_element_hit_proxy()
        }
    }

    /// Compile the forward single-target texture channel visualization.
    pub fn simple_element_color_mask() -> Self {
        Self {
            source: "/Engine/Private/SimpleElementColorChannelMaskPixelShader.usf",
            defines: &[
                "-DFEATURE_LEVEL=6",
                "-DFEATURE_LEVEL_SM4=4",
                "-DTS_VECTOR4=float4",
                "-DTS_TEXTURE2D=Texture2D",
                "-DUSE_FORCE_TEXTURE_MIP=0",
                "-DFORWARD_SHADING=1",
                "-Zpr",
            ],
            entry: "Main",
            profile: "ps_6_0",
        }
    }

    /// Compile masked SimpleElement draws with one forward color attachment.
    pub fn simple_element_masked() -> Self {
        Self {
            source: "/Engine/Private/SimpleElementPixelShader.usf",
            entry: "GammaMaskedMain",
            profile: "ps_6_0",
            defines: &[
                "-DFEATURE_LEVEL=6",
                "-DFEATURE_LEVEL_SM4=4",
                "-DFEATURE_LEVEL_ES3_1=3",
                "-DFORWARD_SHADING=1",
                "-DMaterialFloat4=float4",
                "-DBRANCH=[branch]",
                "-DUSE_709=0",
                "-Zpr",
            ],
        }
    }

    /// Select the material permutation that reads opaque depth for soft particles.
    pub fn particle_depth_fade() -> Self {
        Self {
            entry: "ParticleDepthFadePS",
            ..Self::simple_element_masked()
        }
    }

    /// Copy bounded two-dimensional regions between typed SRV and UAV textures.
    pub fn copy_texture_2d() -> Self {
        Self {
            source: "/Engine/Private/CopyTextureShaders.usf",
            defines: &[
                "-DSRC_TYPE=0",
                "-DDST_TYPE=0",
                "-DVALUE_TYPE=float4",
                "-DTHREADGROUPSIZE_X=8",
                "-DTHREADGROUPSIZE_Y=8",
                "-DTHREADGROUPSIZE_Z=1",
            ],
            entry: "CopyTextureCS",
            profile: "cs_6_0",
        }
    }

    /// Resolve the configured external engine mount without changing the fallback shader tree.
    pub fn external_root() -> Option<PathBuf> {
        std::env::var_os("UE_SHADER_ROOT")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("UE_ENGINE_DIR").map(|v| PathBuf::from(v).join("Shaders")))
    }

    /// Isolate shader objects from authored HLSL.
    pub fn output(&self, root: &Path) -> PathBuf {
        let mut key = blake3::Hasher::new();
        for field in [self.source, self.entry, self.profile]
            .into_iter()
            .chain(self.defines.iter().copied())
        {
            key.update(&(field.len() as u64).to_le_bytes());
            key.update(field.as_bytes());
        }
        root.join("Intermediate/Shaders/D3D12/Global")
            .join(key.finalize().to_hex().as_str())
            .join("Shader.dxil")
    }
}
