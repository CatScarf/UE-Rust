#[path = "MaterialShader.rs"]
mod material;
#[path = "D3DShaderCompilerDXC.rs"]
mod native;
pub use material::{FMaterialShaderCompiler, gbuffer_shader};
use render_core::global::FGlobalShader;
use shader_compiler_common::{FShaderCompilerInput, resolve};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// Resolve DXC from an explicit override or an installed Windows SDK.
fn compiler() -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("UE_DXC") {
        return Ok(path.into());
    }
    let base = PathBuf::from(env::var_os("ProgramFiles(x86)").ok_or("Windows SDK root missing")?)
        .join("Windows Kits/10/bin");
    let mut candidates = Vec::new();
    for entry in fs::read_dir(&base).map_err(|e| format!("Failed to enumerate SDKs: {e}"))? {
        let p = entry
            .map_err(|e| format!("Invalid SDK entry: {e}"))?
            .path()
            .join("x64/dxc.exe");
        if p.is_file() {
            candidates.push(p);
        }
    }
    candidates
        .into_iter()
        .max()
        .ok_or_else(|| format!("DXC missing under {}", base.display()))
}

/// Bind the compiler and runtime libraries to each shader cache entry.
fn compiler_inputs() -> Result<(PathBuf, FShaderCompilerInput), String> {
    let dxc = compiler().map_err(|e| format!("Failed to locate DXC: {e}"))?;
    let mut compiler_key = FShaderCompilerInput::default();
    compiler_key
        .file(&dxc)
        .map_err(|e| format!("DXC fingerprint failed: {e}"))?;
    for lib in ["dxcompiler.dll", "dxil.dll"] {
        let path = dxc.with_file_name(lib);
        if path.is_file() {
            compiler_key
                .file(&path)
                .map_err(|e| format!("DXC library fingerprint failed: {e}"))?;
        }
    }
    Ok((dxc, compiler_key))
}

/// Compile a scene compute permutation without replacing the global shader map.
pub fn material_shader(root: &Path, code: &str) -> Result<Vec<u8>, String> {
    let (dxc, key) = compiler_inputs().map_err(|e| format!("Material compiler inputs: {e}"))?;
    let [_, _, _, _, shader] = FGlobalShader::scene();
    let mut identity = FShaderCompilerInput::default();
    identity.append(code.as_bytes());
    let digest = identity.signature(&[]);
    let folder = root
        .join("Intermediate/Shaders/D3D12/Materials")
        .join(format!(
            "{:032x}",
            u128::from_le_bytes(std::array::from_fn(|i| digest[i]))
        ));
    let output = folder.join("MainCS.dxil");
    let library = FGlobalShader::external_root()
        .as_deref()
        .map(scene_library)
        .transpose()
        .map_err(|e| format!("Material lighting library: {e}"))?;
    compile_stage(
        root,
        &dxc,
        &key,
        shader,
        &output,
        Some(code),
        library.as_ref(),
    )
    .map_err(|e| format!("Compile material permutation: {e}"))?;
    fs::read(&output).map_err(|e| format!("Read {}: {e}", output.display()))
}

/// Compile global shader permutations with embedded D3D12 root signatures.
pub fn compile(root: &Path, editor_material: Option<&str>) -> Result<(), String> {
    let (dxc, compiler_key) =
        compiler_inputs().map_err(|e| format!("Global compiler inputs: {e}"))?;
    let external = FGlobalShader::external_root();
    if let Some(mount) = &external {
        for shader in [
            FGlobalShader::wide_resolve_vertex(),
            FGlobalShader::visibility_clear(),
            FGlobalShader::clear_structured(),
            FGlobalShader::clear_structured_uint4(),
            FGlobalShader::copy_texture_2d(),
            FGlobalShader::simple_element_vertex(),
            FGlobalShader::simple_element_hit_proxy(),
            FGlobalShader::editor_arrow(),
            FGlobalShader::simple_element_color_mask(),
            FGlobalShader::simple_element_masked(),
            FGlobalShader::particle_depth_fade(),
            FGlobalShader::rasterize_to_rects(),
            FGlobalShader::lumen_card_resample(),
            FGlobalShader::dump_texture_float(),
        ]
        .into_iter()
        .chain(FGlobalShader::lumen_card_copy())
        .chain(FGlobalShader::lumen_card_history())
        .chain(FGlobalShader::lumen_card_compression())
        .chain(FGlobalShader::clear_compressed_atlas())
        {
            native::compile(root, mount, &dxc, &compiler_key, &shader, editor_material)
                .map_err(|e| format!("External UE shader {} failed: {e}", shader.entry))?;
        }
    }
    let library = external
        .as_deref()
        .map(scene_library)
        .transpose()
        .map_err(|e| format!("Global lighting library: {e}"))?;
    if let Some(scene) = library.as_ref() {
        for shader in [
            FGlobalShader::lumen_card_direct_lighting(),
            FGlobalShader::lumen_card_shadow_mask(),
            FGlobalShader::transmittance_lut(),
            FGlobalShader::multi_scattered_luminance_lut(),
            FGlobalShader::sky_view_lut(),
        ]
        .into_iter()
        .chain(FGlobalShader::radiosity())
        .chain([
            FGlobalShader::populate_depth(),
            FGlobalShader::resolve_editor_depth(),
        ])
        .chain([FGlobalShader::upscale()])
        .chain([FGlobalShader::fxaa_vertex()])
        .chain(FGlobalShader::fxaa())
        .chain(FGlobalShader::surface_feedback())
        .chain([FGlobalShader::radiosity_without_history()])
        {
            let entry = shader.entry;
            let output = shader.output(root);
            compile_stage(
                root,
                &dxc,
                &compiler_key,
                shader,
                &output,
                None,
                Some(scene),
            )
            .map_err(|e| format!("Compile mounted {entry}: {e}"))?;
        }
    }
    for shader in FGlobalShader::scene().into_iter().chain([
        FGlobalShader::deferred(),
        FGlobalShader::gather_temporal(),
        FGlobalShader::gather_history_fix(),
        FGlobalShader::radiance_cache(),
        FGlobalShader::radiance_cache().inline_rays(),
        FGlobalShader::deferred_filter(),
        FGlobalShader::deferred_probes(),
        FGlobalShader::deferred_probes().inline_rays(),
        FGlobalShader::reflection_world().inline_rays(),
        FGlobalShader::hzb(),
        FGlobalShader::fog_material(),
        FGlobalShader::fog_light(),
        FGlobalShader::fog_integrate(),
        FGlobalShader::height_fog(),
        FGlobalShader::bloom(),
        FGlobalShader::ambient_cubemap_composite(),
        FGlobalShader::lens_flare_downsample(),
        FGlobalShader::motion_blur_apply(),
        FGlobalShader::scene_half_res(),
        FGlobalShader::histogram_clear(),
        FGlobalShader::histogram(),
        FGlobalShader::histogram_convert(),
        FGlobalShader::eye_adaptation(),
        FGlobalShader::combine_luts(),
        FGlobalShader::tonemap(),
        FGlobalShader::authoring_overlay(),
        FGlobalShader::compose_display(false),
        FGlobalShader::compose_display(true),
        FGlobalShader::reflections(),
        FGlobalShader::reflection_world(),
        FGlobalShader::reflection_resolve(),
        FGlobalShader::screen_trace_history(),
        FGlobalShader::reflection_temporal(),
        FGlobalShader::reflection_filter(),
        FGlobalShader::diffuse_indirect_composite(),
    ]) {
        if external.is_some() && shader.profile.starts_with("vs_") {
            continue;
        }
        let output = shader.output(root);
        compile_stage(
            root,
            &dxc,
            &compiler_key,
            shader,
            &output,
            None,
            library.as_ref(),
        )
        .map_err(|e| format!("Compile global stage: {e}"))?;
    }
    for shader in [
        FGlobalShader::lens_flare_blur_vertex(),
        FGlobalShader::lens_flare_blur_pixel(),
        FGlobalShader::lens_flare_composite_vertex(),
        FGlobalShader::lens_flare_composite_pixel(),
        FGlobalShader::post_process_material_composite(),
    ] {
        let entry = shader.entry;
        let output = shader.output(root);
        compile_stage(root, &dxc, &compiler_key, shader, &output, None, None)
            .map_err(|e| format!("Compile post-process shader {entry}: {e}"))?;
    }
    Ok(())
}

struct FSceneShaderLibrary {
    lighting: Vec<u8>,
    populate_depth: Vec<u8>,
    surface_sampling: Vec<u8>,
    upscale: Vec<u8>,
    fxaa: Vec<u8>,
    overlay: Vec<u8>,
    filmic: Vec<u8>,
    height_fog: (Vec<u8>, Vec<u8>),
    volumetric_fog: (Vec<u8>, Vec<u8>),
    hzb_tracing: Vec<u8>,
    screen_tracing: Vec<u8>,
    reflection_denoiser: Vec<u8>,
    reflection_sampling: Vec<u8>,
    feedback_compaction: Vec<u8>,
    eye_adaptation: Vec<u8>,
    radiance_cache: Vec<u8>,
    radiance_gather: Vec<u8>,
    radiance_interpolation: Vec<u8>,
    sky_atmosphere: Vec<u8>,
    reflection_environment: Vec<u8>,
    radiosity: Vec<u8>,
}

/// Link the mounted raster hair model and its transmittance structure without path tracing permutations.
fn link_hair_shading(out: &mut Vec<u8>, common: &[u8], bsdf: &[u8]) -> Result<(), String> {
    use shader_compiler_common::minifier::{self, FShaderDefinitions};
    let shared =
        std::str::from_utf8(common).map_err(|e| format!("Decode hair declarations: {e}"))?;
    let definitions =
        FShaderDefinitions::parse(common).map_err(|e| format!("Parse hair declarations: {e}"))?;
    out.extend_from_slice(b"\n#define MATERIAL_HAIR_USE_BACKLIT 0\n");
    for line in shared
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("#define HAIR_COMPONENT_"))
    {
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
    out.extend_from_slice(
        definitions
            .structure("FHairTransmittanceData")
            .map_err(|e| format!("Link transmittance state: {e}"))?,
    );
    definitions
        .append(out, &[("InitHairTransmittanceData", &["bool"])])
        .map_err(|e| format!("Link transmittance initialization: {e}"))?;
    out.push(b'\n');
    out.extend_from_slice(
        minifier::standalone_entry(common, "HairColorToAbsorption")
            .map_err(|e| format!("Link hair absorption: {e}"))?,
    );
    let text = std::str::from_utf8(bsdf).map_err(|e| format!("Decode hair functions: {e}"))?;
    let (raster, _) = text
        .split_once("#elif HAIR_SHADING_MODEL == HAIR_SHADING_MODEL_DEON_2011_REF")
        .ok_or("Missing raster hair permutation boundary")?;
    if !raster.contains("#if HAIR_SHADING_MODEL == HAIR_SHADING_MODEL_KARIS_2016") {
        return Err("Missing Karis hair permutation".into());
    }
    out.extend_from_slice(
        br#"
struct FGBufferData {
    float3 BaseColor;
    float Metallic;
    float Roughness;
    float Specular;
    float4 CustomData;
};
#define Luminance(rgb) dot(rgb,float3(0.2126390059,0.7151686788,0.0721923154))
"#,
    );
    let definitions = FShaderDefinitions::parse(raster.as_bytes())
        .map_err(|e| format!("Parse hair model: {e}"))?;
    definitions
        .append(
            out,
            &[
                (
                    "KajiyaKayDiffuseAttenuation",
                    &["FGBufferData", "float3", "float3", "half3", "float"],
                ),
                (
                    "EvaluateHairMultipleScattering",
                    &["FHairTransmittanceData", "float", "float3"],
                ),
                ("Hair_g", &["float", "float", "bool"]),
                ("Hair_F", &["float"]),
                (
                    "HairShading",
                    &[
                        "FGBufferData",
                        "float3",
                        "float3",
                        "half3",
                        "float",
                        "FHairTransmittanceData",
                        "float",
                        "float",
                        "uint2",
                    ],
                ),
            ],
        )
        .map_err(|e| format!("Link deferred hair functions: {e}"))?;
    out.extend_from_slice(b"\n#undef Luminance\n#undef MATERIAL_HAIR_USE_BACKLIT\n");
    Ok(())
}

/// Link rectangular area light LTC evaluation and photometric IES profile helpers.
fn append_rect_and_ies(
    bytes: &mut Vec<u8>,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    use shader_compiler_common::minifier::FShaderDefinitions;
    bytes.extend_from_slice(
        b"\n#define SUPPORTS_INDEPENDENT_SAMPLERS 1\n#define USE_SOURCE_TEXTURE 0\n#define USE_IES_PROFILE 1\n#define VISUALIZE_LIGHT_CULLING 0\n#define RECT_LIGHT_SAFE_THRESHOLD 1.0e-4f\nTexture2D<float4> GGXLTCMatTexture : register(t53);\nTexture2D<float4> GGXLTCAmpTexture : register(t54);\nTexture2DArray<float> IESAtlasTexture : register(t55);\nSamplerState SharedBilinearClampedSampler : register(s3);\n#define GGXLTCMatSampler SharedBilinearClampedSampler\n#define GGXLTCAmpSampler SharedBilinearClampedSampler\n#define IESAtlasSampler SharedBilinearClampedSampler\nstruct FRectTexture {};\n",
    );
    let rewrite = |path: &str| -> Result<Vec<u8>, String> {
        let s = String::from_utf8(read(path)?).map_err(|e| format!("Decode {path}: {e}"))?;
        Ok(s.replace("View.GGXLTCMatTexture", "GGXLTCMatTexture")
            .replace("View.GGXLTCAmpTexture", "GGXLTCAmpTexture")
            .replace("View.IESAtlasTexture", "IESAtlasTexture")
            .replace(
                "View.SharedBilinearClampedSampler",
                "SharedBilinearClampedSampler",
            )
            .into_bytes())
    };
    let rect_bytes = rewrite("/Engine/Private/RectLight.ush")?;
    let rect =
        FShaderDefinitions::parse(&rect_bytes).map_err(|e| format!("Parse RectLight: {e}"))?;
    bytes.extend_from_slice(rect.structure("FRect")?);
    for (name, args) in [
        (
            "SampleSourceTexture",
            &["float3", "FRect", "FRectTexture"][..],
        ),
        ("IntegrateEdge", &["float3", "float3"][..]),
        ("PolygonIrradiance", &["float3"][..]),
        (
            "RectIrradianceLambert",
            &["float3", "FRect", "float", "float"][..],
        ),
    ] {
        bytes.extend_from_slice(b"\n");
        bytes.extend_from_slice(rect.conditional(name, args)?);
    }
    bytes.extend_from_slice(b"\n");
    bytes.extend_from_slice(rect.structure("FRectLTC")?);
    rect.append(
        bytes,
        &[
            ("GetRectLTC_GGX", &["float", "float3", "float3", "half"][..]),
            ("GetRectLTC_GGX", &["float", "float3", "half"][..]),
        ],
    )?;
    bytes.extend_from_slice(b"\n");
    bytes.extend_from_slice(rect.conditional(
        "RectApproxLTC",
        &[
            "FRectLTC",
            "half3",
            "float3",
            "FRect",
            "FRectTexture",
            "float3",
        ],
    )?);
    rect.append(
        bytes,
        &[
            (
                "RectGGXApproxLTC",
                &[
                    "float",
                    "float3",
                    "half3",
                    "float3",
                    "FRect",
                    "FRectTexture",
                    "float3",
                ][..],
            ),
            (
                "RectGGXApproxLTC",
                &[
                    "float",
                    "float3",
                    "half3",
                    "float3",
                    "FRect",
                    "FRectTexture",
                ][..],
            ),
            (
                "GetRect",
                &[
                    "float3", "float3", "float3", "float", "float", "float", "float", "bool",
                ][..],
            ),
            ("IsRectVisible", &["FRect"][..]),
        ],
    )?;
    let ies_bytes = rewrite("/Engine/Private/IESLightProfilesCommon.ush")?;
    let ies = FShaderDefinitions::parse(&ies_bytes)
        .map_err(|e| format!("Parse IESLightProfilesCommon: {e}"))?;
    bytes.extend_from_slice(b"\n");
    bytes.extend_from_slice(ies.conditional(
        "ComputeLightProfileMultiplier",
        &["float3", "float3", "float3", "float3", "float"],
    )?);
    Ok(())
}

/// Build the scene library from the mounted color header and exact UE lighting overloads.
fn scene_library(root: &Path) -> Result<FSceneShaderLibrary, String> {
    let mount = root
        .canonicalize()
        .map_err(|e| format!("Resolve UE shader mount: {e}"))?;
    let read = |name: &str| -> Result<Vec<u8>, String> {
        let path = native::source_file(&mount, name)
            .map_err(|e| format!("Resolve library {name}: {e}"))?;
        fs::read(path).map_err(|e| format!("Read library {name}: {e}"))
    };
    let mut bytes = read("/Engine/Private/GammaCorrectionCommon.ush")
        .map_err(|e| format!("Load display functions: {e}"))?;
    use shader_compiler_common::minifier::FShaderDefinitions;
    for (path, functions) in [
        (
            "/Engine/Private/Common.ush",
            &[
                ("Pow2", &["float"][..]),
                ("Pow2", &["float3"][..]),
                ("Square", &["float"][..]),
                ("Pow4", &["float"][..]),
                ("Pow5", &["float"][..]),
            ][..],
        ),
        (
            "/Engine/Private/DynamicLightingCommon.ush",
            &[
                ("RadialAttenuationMask", &["float3"][..]),
                ("RadialAttenuation", &["float3", "half"][..]),
                ("SpotAttenuationMask", &["float3", "float3", "float2"][..]),
                ("SpotAttenuation", &["float3", "float3", "float2"][..]),
            ][..],
        ),
        (
            "/Engine/Private/IntersectionUtils.ush",
            &[(
                "SphereIntersectCone",
                &["float4", "float3", "float3", "float", "float"][..],
            )][..],
        ),
        (
            "/Engine/Private/CapsuleLight.ush",
            &[(
                "LineIrradiance",
                &["float3", "float3", "float", "float", "float", "half3"][..],
            )][..],
        ),
        (
            "/Engine/Private/OctahedralCommon.ush",
            &[
                ("HemiOctahedronToUnitVector", &["float2"][..]),
                ("UnitVectorToHemiOctahedron", &["float3"][..]),
                ("UnitVectorToOctahedron", &["float3"][..]),
                ("OctahedralMapWrapBorder", &["uint2", "uint", "uint"][..]),
                ("OctahedronToUnitVector", &["float2"][..]),
            ][..],
        ),
        (
            "/Engine/Private/RayTracing/RayTracingCommon.ush",
            &[
                ("PackNormalToUInt32", &["float3"][..]),
                ("UnpackNormalFromUInt32", &["uint"][..]),
            ][..],
        ),
        (
            "/Engine/Private/RandomInterleavedGradientNoise.ush",
            &[("InterleavedGradientNoise", &["float2", "float"][..])][..],
        ),
        (
            "/Engine/Private/RandomPCG.ush",
            &[
                ("Rand3DPCG16", &["int3"][..]),
                ("Rand16ToFloat", &["uint"][..]),
            ][..],
        ),
        (
            "/Engine/Private/PackUnpack.ush",
            &[
                ("PackRGB111110", &["float3"][..]),
                ("UnpackRGB111110", &["uint"][..]),
                ("PackR11G11B10F", &["float3"][..]),
                ("UnpackR11G11B10F", &["uint"][..]),
            ][..],
        ),
        (
            "/Engine/Private/Quantization.ush",
            &[("QuantizeFloatColor", &["float3", "float3", "float"][..])][..],
        ),
        (
            "/Engine/Private/MonteCarlo.ush",
            &[
                ("GetTangentBasisFrisvad", &["float3"][..]),
                ("UniformSampleHemisphere", &["float2"][..]),
                ("EquiAreaSphericalMapping", &["float2"][..]),
                ("InverseEquiAreaSphericalMapping", &["float3", "bool"][..]),
                ("UniformSampleSphere", &["float2"][..]),
                ("CosineSampleHemisphere", &["float2"][..]),
                ("GetTangentBasis", &["float3"][..]),
                ("ImportanceSampleGGX", &["float2", "float"][..]),
                ("Hammersley", &["uint", "uint", "uint2"][..]),
                ("Hammersley16", &["uint", "uint", "uint2"][..]),
                ("ConcentricDiskSamplingHelper", &["float2"][..]),
                ("UniformSampleDiskConcentric", &["float2"][..]),
                ("CosineSampleHemisphereWorld", &["float2", "float3"][..]),
            ][..],
        ),
        (
            "/Engine/Private/StochasticLighting/StochasticLightingCommon.ush",
            &[
                ("GetSpecularDominantDirFactor", &["float"][..]),
                ("LumenRGBToYCoCg", &["half3"][..]),
                ("LumenYCoCgToRGB", &["half3"][..]),
            ][..],
        ),
        (
            "/Engine/Private/ParticipatingMediaCommon.ush",
            &[
                ("HenyeyGreensteinPhase", &["float", "float"][..]),
                ("RayleighPhase", &["float"][..]),
            ][..],
        ),
        (
            "/Engine/Private/ShadingCommon.ush",
            &[
                ("DielectricSpecularToF0", &["half"][..]),
                ("ComputeF0", &["half", "half3", "half"][..]),
            ][..],
        ),
        (
            "/Engine/Private/FastMathThirdParty.ush",
            &[
                ("acosFast", &["float"][..]),
                ("asinFast", &["float"][..]),
                ("acosFast4", &["float"][..]),
                ("atan2Fast", &["float", "float"][..]),
            ][..],
        ),
        (
            "/Engine/Private/DeferredShadingCommon.ush",
            &[("AOMultiBounce", &["half3", "half"][..])][..],
        ),
        (
            "/Engine/Private/Lumen/LumenScreenSpaceBentNormal.ush",
            &[
                (
                    "ApproximateConeConeIntersection",
                    &["float", "float", "float"][..],
                ),
                (
                    "CalculateSpecularOcclusion",
                    &["float3", "float", "float", "float3", "float3"][..],
                ),
            ][..],
        ),
        (
            "/Engine/Private/BRDF.ush",
            &[
                ("Diffuse_Lambert", &["half3"][..]),
                ("D_GGX", &["float", "float"][..]),
                ("D_InvGGX", &["float", "float"][..]),
                ("Vis_Cloth", &["float", "float"][..]),
                ("Vis_SmithJointApprox", &["float", "float", "float"][..]),
                ("F_Schlick", &["float3", "float"][..]),
                ("EnvBRDFApproxLazarov", &["half", "half"][..]),
                ("EnvBRDFApprox", &["half3", "half", "half"][..]),
            ][..],
        ),
    ] {
        let header = read(path).map_err(|e| format!("Load {path}: {e}"))?;
        let definitions =
            FShaderDefinitions::parse(&header).map_err(|e| format!("Parse {path}: {e}"))?;
        definitions
            .append(&mut bytes, functions)
            .map_err(|e| format!("Link {path}: {e}"))?;
        if path.ends_with("/CapsuleLight.ush") {
            let wrap = definitions
                .conditional("SphereHorizonCosWrap", &["float", "float"])
                .map_err(|e| format!("Link spherical source horizon: {e}"))?;
            bytes.push(b'\n');
            bytes.extend_from_slice(wrap);
        }
        if path.ends_with("/BRDF.ush") {
            bytes.extend_from_slice(b"\nTexture2D PreIntegratedGF : register(t18);\nSamplerState PreIntegratedGFSampler : register(s0);\n#define Texture2DSampleLevel(tex,samp,coord,lod) tex.SampleLevel(samp,coord,lod)\n");
            definitions
                .append(&mut bytes, &[("EnvBRDF", &["half3", "half", "half"][..])])
                .map_err(|e| format!("Link environment BRDF: {e}"))?;
            bytes.extend_from_slice(b"\n#undef Texture2DSampleLevel\n");
        }
        if path.ends_with("/MonteCarlo.ush") {
            for name in ["VisibleGGXPDF_aniso", "ImportanceSampleVisibleGGX"] {
                let args = if name == "VisibleGGXPDF_aniso" {
                    ["float3", "float3", "float2", "bool"]
                } else {
                    ["float2", "float2", "float3", "bool"]
                };
                let source = definitions
                    .conditional(name, &args)
                    .map_err(|e| format!("Link {name}: {e}"))?;
                bytes.push(b'\n');
                bytes.extend_from_slice(source);
            }
        }
    }
    append_rect_and_ies(&mut bytes, &read)
        .map_err(|e| format!("Link rect and IES shaders: {e}"))?;
    let common = read("/Engine/Private/HairShadingCommon.ush")
        .map_err(|e| format!("Load hair interface: {e}"))?;
    let bsdf =
        read("/Engine/Private/HairBsdf.ush").map_err(|e| format!("Load hair shading: {e}"))?;
    link_hair_shading(&mut bytes, &common, &bsdf)
        .map_err(|e| format!("Build hair shading library: {e}"))?;
    let sh = read("/Engine/Private/SHCommon.ush")
        .map_err(|e| format!("Load spherical harmonics: {e}"))?;
    let definitions =
        FShaderDefinitions::parse(&sh).map_err(|e| format!("Parse SH shader definitions: {e}"))?;
    for ty in [
        "FTwoBandSHVector",
        "FTwoBandSHVectorRGB",
        "FThreeBandSHVector",
        "FThreeBandSHVectorRGB",
    ] {
        bytes.push(b'\n');
        bytes.extend_from_slice(
            definitions
                .structure(ty)
                .map_err(|e| format!("Link {ty}: {e}"))?,
        );
    }
    let functions: &[(&str, &[&str])] = &[
        ("MulSH", &["FTwoBandSHVector", "half"]),
        ("MulSH", &["FTwoBandSHVectorRGB", "half"]),
        ("MulSH", &["FTwoBandSHVector", "half3"]),
        ("AddSH", &["FTwoBandSHVector", "FTwoBandSHVector"]),
        ("AddSH", &["FTwoBandSHVectorRGB", "FTwoBandSHVectorRGB"]),
        ("DotSH", &["FTwoBandSHVector", "FTwoBandSHVector"]),
        ("DotSH", &["FTwoBandSHVectorRGB", "FTwoBandSHVector"]),
        ("SHBasisFunction", &["half3"]),
        ("CalcDiffuseTransferSH", &["half3", "half"]),
        ("DotSH3", &["FThreeBandSHVector", "FThreeBandSHVector"]),
        ("DotSH3", &["FThreeBandSHVectorRGB", "FThreeBandSHVector"]),
        ("MulSH3", &["FThreeBandSHVector", "half"]),
        ("AddSH3", &["FThreeBandSHVector", "FThreeBandSHVector"]),
        (
            "AddSH3",
            &["FThreeBandSHVectorRGB", "FThreeBandSHVectorRGB"],
        ),
        ("SHBasisFunction3", &["half3"]),
        ("CalcDiffuseTransferSH3", &["half3", "half"]),
        (
            "EvaluateSHIrradiance",
            &["float3", "float", "FThreeBandSHVectorRGB"],
        ),
    ];
    for (name, args) in functions {
        bytes.push(b'\n');
        bytes.extend_from_slice(
            definitions
                .conditional(name, args)
                .map_err(|e| format!("Link SH operation {name}: {e}"))?,
        );
    }
    bytes.push(b'\n');
    let cards = read("/Engine/Private/Lumen/LumenCardCommon.ush")
        .map_err(|e| format!("Load mesh card accessors: {e}"))?;
    let sampling = read("/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCacheSampling.ush")
        .map_err(|e| format!("Load hardware surface lookup: {e}"))?;
    let surface = read("/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCache.ush")
        .map_err(|e| format!("Load surface data: {e}"))?;
    let mut surface_sampling = shader_compiler_common::minifier::lumen_surface_sampling(
        std::str::from_utf8(&cards).map_err(|e| format!("Decode card accessors: {e}"))?,
        std::str::from_utf8(&sampling).map_err(|e| format!("Decode surface sampling: {e}"))?,
        &surface,
        &read("/Engine/Private/Lumen/LumenCardTile.ush")
            .map_err(|e| format!("Load card tiles: {e}"))?,
        &read("/Engine/Private/Lumen/LumenFloatQuantization.ush")
            .map_err(|e| format!("Load cache quantization: {e}"))?,
        &read("/Engine/Private/Lumen/LumenDiffuseColorBoost.ush")
            .map_err(|e| format!("Load cache albedo: {e}"))?,
    )
    .map_err(|e| format!("Link hardware surface sampling: {e}"))?;
    shader_compiler_common::minifier::lumen_ray_cone(
        &mut surface_sampling,
        &read("/Engine/Private/RayTracing/RayTracingRayCone.ush")
            .map_err(|e| format!("Read ray cone operations: {e}"))?,
    )
    .map_err(|e| format!("Link reflection ray cones: {e}"))?;
    shader_compiler_common::minifier::lumen_direct_lighting(
        &mut surface_sampling,
        &read("/Engine/Private/Lumen/LumenCardTile.ush")
            .map_err(|e| format!("Read card tile layout: {e}"))?,
        &read("/Engine/Private/Lumen/LumenSceneLighting.ush")
            .map_err(|e| format!("Read surface lighting: {e}"))?,
        &read("/Engine/Private/Lumen/LumenSceneDirectLighting.ush")
            .map_err(|e| format!("Read visibility encoding: {e}"))?,
        &read("/Engine/Private/Lumen/LumenSceneDirectLightingCulling.usf")
            .map_err(|e| format!("Read tile selection: {e}"))?,
        &read("/Engine/Private/Common.ush").map_err(|e| format!("Read card bounds: {e}"))?,
    )
    .map_err(|e| format!("Link card light culling: {e}"))?;
    let radiosity = shader_compiler_common::minifier::lumen_radiosity(
        &read("/Engine/Private/Lumen/Radiosity/LumenRadiosity.ush")
            .map_err(|e| format!("Read radiosity sampling: {e}"))?,
        &read("/Engine/Private/Lumen/Radiosity/LumenRadiosity.usf")
            .map_err(|e| format!("Read radiosity kernels: {e}"))?,
    )
    .map_err(|e| format!("Link Lumen radiosity: {e}"))?;
    let sky_atmosphere = shader_compiler_common::minifier::sky_atmosphere(
        &read("/Engine/Private/Common.ush")
            .map_err(|e| format!("Load sphere intersections: {e}"))?,
        &read("/Engine/Private/SkyAtmosphereCommon.ush")
            .map_err(|e| format!("Load atmosphere medium: {e}"))?,
        &read("/Engine/Private/SkyAtmosphere.usf")
            .map_err(|e| format!("Load atmosphere integration: {e}"))?,
    )
    .map_err(|e| format!("Link atmosphere capture: {e}"))?;
    let reflection_environment = shader_compiler_common::minifier::reflection_environment(
        &read("/Engine/Private/ReflectionEnvironmentShaders.usf")
            .map_err(|e| format!("Read sky convolution: {e}"))?,
        &read("/Engine/Private/ReflectionEnvironmentShared.ush")
            .map_err(|e| format!("Read capture parameters: {e}"))?,
        &read("/Engine/Private/Lumen/LumenTracingCommon.ush")
            .map_err(|e| format!("Read Lumen sky lookup: {e}"))?,
    )
    .map_err(|e| format!("Link reflection environment: {e}"))?;
    let interpolation = read("/Engine/Private/Lumen/LumenRadianceCacheInterpolation.ush")
        .map_err(|e| format!("Read radiance cache depth header: {e}"))?;
    let radiance_interpolation = shader_compiler_common::minifier::lumen_radiance_interpolation(
        &interpolation,
        &read("/Engine/Private/Common.ush")
            .map_err(|e| format!("Read radiance probe geometry: {e}"))?,
    )
    .map_err(|e| format!("Build mounted radiance interpolation: {e}"))?;
    let radiance_gather = shader_compiler_common::minifier::lumen_radiance_gather(
        &interpolation,
        &read("/Engine/Private/Lumen/LumenRadianceCache.usf")
            .map_err(|e| format!("Read radiance probe filter: {e}"))?,
    )
    .map_err(|e| format!("Build mounted radiance gather: {e}"))?;
    let radiance_cache = shader_compiler_common::minifier::lumen_radiance_cache(
        &interpolation,
        &read("/Engine/Private/Lumen/LumenRadianceCacheTracingCommon.ush")
            .map_err(|e| format!("Read radiance cache trace header: {e}"))?,
        &read("/Engine/Private/Lumen/LumenRadianceCacheUpdate.usf")
            .map_err(|e| format!("Read radiance cache update pass: {e}"))?,
    )
    .map_err(|e| format!("Build mounted probe library: {e}"))?;
    let eye_adaptation = shader_compiler_common::minifier::eye_adaptation(
        &read("/Engine/Private/PostProcessHistogramCommon.ush")
            .map_err(|e| format!("Read luminance functions: {e}"))?,
        &read("/Engine/Private/Histogram.usf")
            .map_err(|e| format!("Read histogram scatter: {e}"))?,
        &read("/Engine/Private/PostProcessEyeAdaptation.usf")
            .map_err(|e| format!("Read exposure reduction: {e}"))?,
    )
    .map_err(|e| format!("Build exposure library: {e}"))?;
    let feedback_compaction = shader_compiler_common::minifier::lumen_feedback_compaction(
        &read("/Engine/Private/Hash.ush").map_err(|e| format!("Read feedback hash: {e}"))?,
        &read("/Engine/Private/GPUFeedbackCompaction.usf")
            .map_err(|e| format!("Read feedback kernels: {e}"))?,
    )
    .map_err(|e| format!("Build feedback library: {e}"))?;
    let denoiser_file = |name: &str| {
        read(&format!("/Engine/Private/Lumen/{name}"))
            .map_err(|e| format!("Read reflection denoiser {name}: {e}"))
    };
    let reflection_sampling = shader_compiler_common::minifier::lumen_reflection_sampling(
        &denoiser_file("LumenReflectionCommon.ush")?,
        &denoiser_file("LumenReflections.usf")?,
        &denoiser_file("LumenReflectionsCombine.ush")?,
        &read("/Engine/Private/DiffuseIndirectComposite.usf")
            .map_err(|e| format!("Read indirect composite: {e}"))?,
    )
    .map_err(|e| format!("Build reflection sampling library: {e}"))?;
    let reflection_denoiser = shader_compiler_common::minifier::lumen_reflection_denoiser(
        shader_compiler_common::minifier::FReflectionDenoiserSources {
            common: &read("/Engine/Private/Common.ush")
                .map_err(|e| format!("Read denoiser math: {e}"))?,
            stochastic: &read("/Engine/Private/StochasticLighting/StochasticLightingCommon.ush")
                .map_err(|e| format!("Read denoiser sampling: {e}"))?,
            denoiser: &denoiser_file("LumenReflectionDenoiserCommon.ush")?,

            reflection: &denoiser_file("LumenReflectionCommon.ush")?,
            temporal: &denoiser_file("LumenReflectionDenoiserTemporal.usf")?,
            spatial: &denoiser_file("LumenReflectionDenoiserSpatial.usf")?,
        },
    )
    .map_err(|e| format!("Build reflection denoiser: {e}"))?;
    let screen_tracing = shader_compiler_common::minifier::lumen_screen_tracing(
        &read("/Engine/Private/Lumen/LumenScreenTracing.ush")
            .map_err(|e| format!("Read Lumen screen history: {e}"))?,
        &read("/Engine/Private/SSRT/SSRTRayCast.ush")
            .map_err(|e| format!("Read SSRT sampling: {e}"))?,
        &read("/Engine/Private/Common.ush")
            .map_err(|e| format!("Read sphere intersection: {e}"))?,
        &denoiser_file("LumenReflectionHardwareRayTracing.usf")?,
    )
    .map_err(|e| format!("Build Lumen scene history: {e}"))?;
    let fog_source = read("/Engine/Private/HeightFogCommon.ush")
        .map_err(|e| format!("Read height fog integrator: {e}"))?;
    let volumetric_fog = shader_compiler_common::minifier::volumetric_fog(
        &read("/Engine/Private/VolumetricFog.usf")
            .map_err(|e| format!("Read volumetric fog kernels: {e}"))?,
        &fog_source,
        &read("/Engine/Private/Froxel/FroxelGrid.ush")
            .map_err(|e| format!("Read froxel grid library: {e}"))?,
    )
    .map_err(|e| format!("Link volume grid and filters: {e}"))?;
    let populate_depth = shader_compiler_common::minifier::populate_depth(
        &read("/Engine/Private/PostProcessCompositePrimitives.usf")
            .map_err(|e| format!("Read editor coverage pass: {e}"))?,
    )
    .map_err(|e| format!("Load native scene depth pass: {e}"))?;
    let upscale = shader_compiler_common::minifier::upscale(
        &read("/Engine/Private/PostProcessUpscale.usf")
            .map_err(|e| format!("Read upscale pass: {e}"))?,
        &read("/Engine/Private/TextureSampling.ush")
            .map_err(|e| format!("Read texture filtering: {e}"))?,
    )
    .map_err(|e| format!("Link native spatial upscaling: {e}"))?;
    let fxaa = shader_compiler_common::minifier::fxaa(
        &read("/Engine/Private/FXAAShader.usf").map_err(|e| format!("Read FXAA shader: {e}"))?,
        &read("/Engine/Private/Fxaa3_11.ush").map_err(|e| format!("Read FXAA kernels: {e}"))?,
    )
    .map_err(|e| format!("Assemble FXAA shader: {e}"))?;
    let overlay = shader_compiler_common::minifier::authoring_overlay(
        &read("/Engine/Private/PostProcessAuthoringOverlay.usf")
            .map_err(|e| format!("Read authoring overlay: {e}"))?,
    )
    .map_err(|e| format!("Link display composition: {e}"))?;
    let filmic = shader_compiler_common::minifier::filmic_lut(
        &read("/Engine/Private/ACES/ACESCommon.ush")
            .map_err(|e| format!("Read ACES transforms: {e}"))?,
        &read("/Engine/Private/TonemapCommon.ush").map_err(|e| format!("Read film curve: {e}"))?,
        &read("/Engine/Private/PostProcessCommon.ush")
            .map_err(|e| format!("Read grading helpers: {e}"))?,
        &read("/Engine/Private/PostProcessCombineLUTs.usf")
            .map_err(|e| format!("Read LUT generation: {e}"))?,
        &read("/Engine/Private/PostProcessTonemap.usf")
            .map_err(|e| format!("Read display lookup: {e}"))?,
    )
    .map_err(|e| format!("Link filmic operators: {e}"))?;
    let height_fog = shader_compiler_common::minifier::height_fog_common(
        &fog_source,
        &read("/Engine/Private/Lumen/LumenTracingCommon.ush")
            .map_err(|e| format!("Read Lumen height fog: {e}"))?,
    )
    .map_err(|e| format!("Link height fog library: {e}"))?;
    let hzb_tracing = shader_compiler_common::minifier::lumen_hzb_tracing(
        &read("/Engine/Private/Common.ush").map_err(|e| format!("Read HZB clip helpers: {e}"))?,
        &read("/Engine/Private/HZBTracing.ush").map_err(|e| format!("Read HZB traversal: {e}"))?,
    )
    .map_err(|e| format!("Build hierarchical tracing library: {e}"))?;
    Ok(FSceneShaderLibrary {
        populate_depth,
        upscale,
        fxaa,
        overlay,
        filmic,
        height_fog,
        volumetric_fog,
        hzb_tracing,
        screen_tracing,
        reflection_denoiser,
        reflection_sampling,
        feedback_compaction,
        eye_adaptation,
        radiance_cache,
        radiance_gather,
        radiance_interpolation,
        reflection_environment,
        radiosity,
        sky_atmosphere,
        lighting: bytes,
        surface_sampling,
    })
}

/// Resolve dependencies and compile one DXIL entry with optional generated material code.
fn compile_stage(
    root: &Path,
    dxc: &Path,
    compiler_key: &FShaderCompilerInput,
    shader: FGlobalShader,
    output: &Path,
    material_code: Option<&str>,
    library: Option<&FSceneShaderLibrary>,
) -> Result<(), String> {
    let source =
        resolve(root, shader.source).map_err(|e| format!("Failed to resolve scene pass: {e}"))?;
    let scene = resolve(root, "/Engine/Private/RayTracing/RayTracingDebug.usf")
        .map_err(|e| format!("Scene helpers: {e}"))?;
    let common = resolve(root, "/Engine/Private/RayTracing/RayTracingCommon.ush")
        .map_err(|e| format!("Invalid common include: {e}"))?;
    let material = resolve(root, "/Engine/Private/MaterialTemplate.ush")
        .map_err(|e| format!("Material include failed: {e}"))?;
    let selection = resolve(root, "/Engine/Private/PostProcessSelectionOutline.usf")
        .map_err(|e| format!("Selection shader failed: {e}"))?;
    let irradiance = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeCommon.ush")
        .map_err(|e| format!("Probe irradiance include: {e}"))?;
    let filter = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeFiltering.usf")
        .map_err(|e| format!("Probe filter include failed: {e}"))?;
    let lut = resolve(root, "/Engine/Private/PostProcessCombineLUTs.usf")
        .map_err(|e| format!("Resolve LUT generation: {e}"))?;
    let authoring = resolve(root, "/Engine/Private/PostProcessAuthoringOverlay.usf")
        .map_err(|e| format!("Resolve authoring overlay: {e}"))?;
    let display = resolve(root, "/Engine/Private/PostProcessTonemap.usf")
        .map_err(|e| format!("Resolve display lookup: {e}"))?;
    let height_fog = resolve(root, "/Engine/Private/HeightFogCommon.ush")
        .map_err(|e| format!("Height fog dependency: {e}"))?;
    let volume = resolve(root, "/Engine/Private/VolumetricFog.usf")
        .map_err(|e| format!("Volume shader dependency: {e}"))?;
    let bloom = resolve(root, "/Engine/Private/PostProcessBloom.usf")
        .map_err(|e| format!("Resolve bloom: {e}"))?;
    let ambient_cubemap = resolve(root, "/Engine/Private/AmbientCubemapComposite.usf")
        .map_err(|e| format!("Resolve ambient cubemap shader: {e}"))?;
    let lens_flares = resolve(root, "/Engine/Private/PostProcessLensFlares.usf")
        .map_err(|e| format!("Resolve lens flares shader: {e}"))?;
    let motion_blur = resolve(root, "/Engine/Private/MotionBlur/MotionBlurApply.usf")
        .map_err(|e| format!("Resolve motion blur shader: {e}"))?;
    let eye = resolve(root, "/Engine/Private/PostProcessEyeAdaptation.usf")
        .map_err(|e| format!("Exposure include: {e}"))?;
    let reflection_temporal = resolve(
        root,
        "/Engine/Private/Lumen/LumenReflectionDenoiserTemporal.usf",
    )
    .map_err(|e| format!("Resolve temporal reflection shader: {e}"))?;
    let reflection_spatial = resolve(
        root,
        "/Engine/Private/Lumen/LumenReflectionDenoiserSpatial.usf",
    )
    .map_err(|e| format!("Resolve spatial reflection shader: {e}"))?;
    let composite = resolve(root, "/Engine/Private/DiffuseIndirectComposite.usf")
        .map_err(|e| format!("Resolve indirect lighting composite: {e}"))?;
    let reflection_resolve = resolve(root, "/Engine/Private/Lumen/LumenReflectionResolve.usf")
        .map_err(|e| format!("Resolve reflection reconstruction: {e}"))?;
    let reflection = resolve(root, "/Engine/Private/Lumen/LumenReflectionTracing.usf")
        .map_err(|e| format!("Resolve reflection shader: {e}"))?;
    let atmosphere = resolve(root, "/Engine/Private/SkyAtmosphere.usf")
        .map_err(|e| format!("Resolve atmosphere adapter: {e}"))?;
    let hzb =
        resolve(root, "/Engine/Private/HZB.usf").map_err(|e| format!("Hierarchy include: {e}"))?;
    let cascades = resolve(root, "/Engine/Private/ShadowProjectionPixelShader.usf")
        .map_err(|e| format!("Cascade projection include: {e}"))?;
    let shadow_projection = resolve(root, "/Engine/Private/ShadowProjectionCommon.ush")
        .map_err(|e| format!("Shadow projection include: {e}"))?;
    let bent_normal = resolve(root, "/Engine/Private/Lumen/LumenScreenSpaceBentNormal.usf")
        .map_err(|e| format!("Short range occlusion include: {e}"))?;
    let gather_data = resolve(
        root,
        "/Engine/Private/Lumen/LumenScreenProbeGatherScreenData.usf",
    )
    .map_err(|e| format!("Probe receiver data include: {e}"))?;
    let importance = resolve(
        root,
        "/Engine/Private/Lumen/LumenScreenProbeImportanceSampling.usf",
    )
    .map_err(|e| format!("Probe importance sampling include: {e}"))?;
    let radiosity = resolve(root, "/Engine/Private/Lumen/Radiosity/LumenRadiosity.usf")
        .map_err(|e| format!("Radiosity include: {e}"))?;
    let culling = resolve(
        root,
        "/Engine/Private/Lumen/Radiosity/LumenRadiosityCulling.usf",
    )
    .map_err(|e| format!("Radiosity culling: {e}"))?;
    let transport = resolve(
        root,
        "/Engine/Private/Lumen/Radiosity/LumenRadiosityHardwareRayTracing.usf",
    )
    .map_err(|e| format!("Radiosity transport: {e}"))?;
    let cache = resolve(root, "/Engine/Private/Lumen/LumenRadianceCache.usf")
        .map_err(|e| format!("Resolve radiance cache: {e}"))?;
    let card_direct = resolve(root, "/Engine/Private/Lumen/LumenSceneDirectLighting.usf")
        .map_err(|e| format!("Resolve direct card lighting: {e}"))?;
    let card_culling = resolve(
        root,
        "/Engine/Private/Lumen/LumenSceneDirectLightingCulling.usf",
    )
    .map_err(|e| format!("Resolve light tile culling: {e}"))?;
    let card_mask = resolve(
        root,
        "/Engine/Private/Lumen/LumenSceneDirectLightingShadowMask.usf",
    )
    .map_err(|e| format!("Resolve shadow mask generation: {e}"))?;
    let card_shadows = resolve(
        root,
        "/Engine/Private/Lumen/LumenSceneDirectLightingHardwareRayTracing.usf",
    )
    .map_err(|e| format!("Resolve shadow mask tracing: {e}"))?;
    let sky_filter = resolve(root, "/Engine/Private/ReflectionEnvironmentShaders.usf")
        .map_err(|e| format!("Resolve sky convolution shader: {e}"))?;
    let cache_update = resolve(root, "/Engine/Private/Lumen/LumenRadianceCacheUpdate.usf")
        .map_err(|e| format!("Resolve LumenRadianceCacheUpdate.usf: {e}"))?;
    let history_common = resolve(
        root,
        "/Engine/Private/StochasticLighting/StochasticLightingCommon.ush",
    )
    .map_err(|e| format!("Resolve stochastic history encoding: {e}"))?;
    let classification = resolve(
        root,
        "/Engine/Private/StochasticLighting/StochasticLightingTileClassification.usf",
    )
    .map_err(|e| format!("Resolve stochastic history classification: {e}"))?;
    let gather_temporal = resolve(
        root,
        "/Engine/Private/Lumen/LumenScreenProbeGatherTemporal.usf",
    )
    .map_err(|e| format!("Resolve LumenScreenProbeGatherTemporal.usf: {e}"))?;
    let history_fix = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeHistoryFix.usf")
        .map_err(|e| format!("Resolve LumenScreenProbeHistoryFix.usf: {e}"))?;
    let interpolation = resolve(
        root,
        "/Engine/Private/Lumen/LumenRadianceCacheInterpolation.ush",
    )
    .map_err(|e| format!("Resolve cache interpolation: {e}"))?;
    let placement = resolve(root, "/Engine/Private/Lumen/LumenScreenProbePlacement.ush")
        .map_err(|e| format!("Adaptive probe placement include: {e}"))?;
    let temporal = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeTemporal.ush")
        .map_err(|e| format!("Probe reprojection include: {e}"))?;
    let tracing = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeTracing.usf")
        .map_err(|e| format!("Probe trace include: {e}"))?;
    let inline = resolve(
        root,
        "/Engine/Private/Lumen/LumenHardwareRayTracingCommon.ush",
    )
    .map_err(|e| format!("Resolve inline ray tracing: {e}"))?;
    let probes = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeGather.usf")
        .map_err(|e| format!("Screen probe include failed: {e}"))?;
    let tonemap = resolve(root, "/Engine/Private/TonemapCommon.ush")
        .map_err(|e| format!("Tone mapping include failed: {e}"))?;
    let lighting = resolve(root, "/Engine/Private/DeferredLightingCommon.ush")
        .map_err(|e| format!("Local light include: {e}"))?;
    let brdf = resolve(root, "/Engine/Private/BRDF.ush")
        .map_err(|e| format!("BRDF include failed: {e}"))?;

    let mut args = Vec::new();
    if library.is_some() {
        args.extend([
            "-HV",
            "2021",
            "-DUE_EXTERNAL_GAMMA=1",
            "-DUE_EXTERNAL_BRDF=1",
            "-DGGX_BOUNDED_VNDF_SAMPLING=1",
            "-DPI=3.14159265358979323846",
            "-DPLATFORM_PREFER_SRGB_BRANCH=1",
        ]);
    }
    args.extend(["-WX", "-Ges", "-T", shader.profile, "-E", shader.entry]);
    let mut key = compiler_key.clone();
    key.append(b"scene-virtual-includes-v1");
    if let Some(bytes) = library {
        key.append(&bytes.lighting);
        key.append(&bytes.surface_sampling);
        key.append(&bytes.volumetric_fog.0);
        key.append(&bytes.volumetric_fog.1);
        if shader.source == FGlobalShader::populate_depth().source {
            key.append(&bytes.populate_depth);
        }
        if shader.source == FGlobalShader::upscale().source {
            key.append(&bytes.upscale);
        }
        if shader.source == FGlobalShader::fxaa_vertex().source {
            key.append(&bytes.fxaa);
        }
        key.append(&bytes.overlay);
        key.append(&bytes.filmic);
        key.append(&bytes.height_fog.0);
        key.append(&bytes.height_fog.1);
        key.append(&bytes.hzb_tracing);
        key.append(&bytes.screen_tracing);
        key.append(&bytes.reflection_denoiser);
        key.append(&bytes.reflection_sampling);
        key.append(&bytes.feedback_compaction);
        key.append(&bytes.eye_adaptation);
        key.append(&bytes.radiance_cache);
        key.append(&bytes.radiance_gather);
        key.append(&bytes.radiance_interpolation);
        key.append(&bytes.sky_atmosphere);
        key.append(&bytes.reflection_environment);
        key.append(&bytes.radiosity);
    }
    for arg in &args {
        key.append(arg.as_bytes());
    }
    for define in shader.defines {
        key.append(define.as_bytes());
    }
    for input in [
        &source,
        &scene,
        &common,
        &material,
        &brdf,
        &selection,
        &tonemap,
        &inline,
        &probes,
        &filter,
        &irradiance,
        &radiosity,
        &transport,
        &culling,
        &atmosphere,
        &hzb,
        &bloom,
        &ambient_cubemap,
        &lens_flares,
        &motion_blur,
        &eye,
        &lut,
        &authoring,
        &display,
        &height_fog,
        &volume,
        &reflection,
        &reflection_resolve,
        &composite,
        &reflection_temporal,
        &reflection_spatial,
        &tracing,
        &temporal,
        &bent_normal,
        &placement,
        &cache,
        &cache_update,
        &sky_filter,
        &card_direct,
        &card_culling,
        &card_mask,
        &card_shadows,
        &history_common,
        &classification,
        &gather_temporal,
        &history_fix,
        &interpolation,
        &importance,
        &gather_data,
        &shadow_projection,
        &cascades,
        &lighting,
    ] {
        key.file(input)
            .map_err(|e| format!("Failed to fingerprint {}: {e}", shader.entry))?;
    }
    if let Some(code) = material_code {
        key.append(b"COMPILED_MATERIAL");
        key.append(code.as_bytes());
    }
    if key
        .matches(output)
        .map_err(|e| format!("Failed to check {}: {e}", shader.entry))?
    {
        return Ok(());
    }
    fs::create_dir_all(output.parent().ok_or("Invalid shader directory")?)
        .map_err(|e| format!("Shader output directory failed: {e}"))?;
    let mut generated = Vec::new();
    let mut input = String::new();
    if let Some(library) = library {
        generated.push((
            "/Engine/Generated/PostProcessCombineLUTs.usf".into(),
            library.filmic.clone(),
        ));
        generated.push((
            "/Engine/Generated/PostProcessAuthoringOverlay.usf".into(),
            library.overlay.clone(),
        ));
        if shader.source == FGlobalShader::populate_depth().source {
            generated.push((
                "/Engine/Generated/PostProcessCompositePrimitives.usf".into(),
                library.populate_depth.clone(),
            ));
        } else if shader.source == FGlobalShader::upscale().source {
            generated.push((
                "/Engine/Generated/PostProcessUpscale.usf".into(),
                library.upscale.clone(),
            ));
        } else if shader.source == FGlobalShader::fxaa_vertex().source {
            generated.push((
                "/Engine/Generated/FXAAShader.usf".into(),
                library.fxaa.clone(),
            ));
        } else {
            input.push_str("#include \"/Engine/Generated/Lighting.ush\"\n");
        }
        generated.push((
            "/Engine/Generated/Lighting.ush".into(),
            library.lighting.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenCardScene.ush".into(),
            library.surface_sampling.clone(),
        ));
        generated.push((
            "/Engine/Generated/FroxelGrid.ush".into(),
            library.volumetric_fog.0.clone(),
        ));
        generated.push((
            "/Engine/Generated/VolumetricFog.usf".into(),
            library.volumetric_fog.1.clone(),
        ));
        generated.push((
            "/Engine/Generated/HeightFogCommon.ush".into(),
            library.height_fog.0.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenTracingCommon.ush".into(),
            library.height_fog.1.clone(),
        ));
        generated.push((
            "/Engine/Generated/HZBTracing.ush".into(),
            library.hzb_tracing.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenScreenTracing.ush".into(),
            library.screen_tracing.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenReflectionDenoiserCommon.ush".into(),
            library.reflection_denoiser.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenReflectionsCombine.ush".into(),
            library.reflection_sampling.clone(),
        ));
        generated.push((
            "/Engine/Generated/GPUFeedbackCompaction.ush".into(),
            library.feedback_compaction.clone(),
        ));
        generated.push((
            "/Engine/Generated/PostProcessEyeAdaptation.ush".into(),
            library.eye_adaptation.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenRadianceCache.ush".into(),
            library.radiance_cache.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenRadianceCacheGather.ush".into(),
            library.radiance_gather.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenRadianceCacheInterpolation.ush".into(),
            library.radiance_interpolation.clone(),
        ));
        generated.push((
            "/Engine/Generated/LumenRadiosity.ush".into(),
            library.radiosity.clone(),
        ));
        generated.push((
            "/Engine/Generated/SkyAtmosphere.ush".into(),
            library.sky_atmosphere.clone(),
        ));
        generated.push((
            "/Engine/Generated/ReflectionEnvironment.ush".into(),
            library.reflection_environment.clone(),
        ));
    }
    input.push_str(&format!("#include \"{}\"\n", shader.source));
    let local = root
        .join("Engine/Shaders")
        .canonicalize()
        .map_err(|e| format!("Resolve scene shader directory: {e}"))?;
    args.extend_from_slice(shader.defines);
    if let Some(code) = material_code {
        args.push("-DCOMPILED_MATERIAL=1");
        generated.push((
            "/Engine/Private/RayTracing/GeneratedMaterial.ush".into(),
            code.as_bytes().to_vec(),
        ));
    }
    let (bytes, _) = native::run(dxc, &local, input.as_bytes(), &args, generated)
        .map_err(|e| format!("Compile scene {}: {e}", shader.entry))?;
    fs::write(output, bytes).map_err(|e| format!("Write scene DXIL: {e}"))?;
    key.save(output)
        .map_err(|e| format!("Shader cache write failed for {}: {e}", shader.entry))?;
    Ok(())
}
