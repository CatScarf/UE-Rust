use super::{FGlobalShader, compiler_inputs, native};
use shader_compiler_common::minifier::{self, FShaderDefinitions};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct FMaterialInterface {
    card_capture: bool,
    scene_depth: bool,
    sky_light: bool,
    scene_color: bool,
    custom_depth: bool,
    custom_stencil: bool,
    translated_position: bool,
    tangent_space: bool,
    separate_color: bool,
    separate_extra_uv: bool,
    textures: usize,
}

struct FLinkedMaterial {
    prefix: Vec<u8>,
    suffix: Vec<u8>,
}

struct FCompilerSession {
    mount: PathBuf,
    dxc: PathBuf,
    key: super::FShaderCompilerInput,
    signatures: BTreeMap<FMaterialInterface, FLinkedMaterial>,
}

/// Keep immutable compiler inputs and the mounted interfaces for one renderer's shader map.
#[derive(Default)]
pub struct FMaterialShaderCompiler {
    session: Option<FCompilerSession>,
}

impl FCompilerSession {
    /// Snapshot the compiler fingerprint and resolve the configured shader mount.
    fn new() -> Result<Self, String> {
        let mount = FGlobalShader::external_root()
            .ok_or("Missing engine shader directory")?
            .canonicalize()
            .map_err(|e| format!("Resolve material shader directory: {e}"))?;
        let (dxc, key) = compiler_inputs().map_err(|e| format!("Identify material DXC: {e}"))?;
        Ok(Self {
            mount,
            dxc,
            key,
            signatures: BTreeMap::new(),
        })
    }

    /// Reuse the parsed native interface while keeping material expression bodies independent.
    fn assemble(&mut self, expressions: &str, textures: usize) -> Result<Vec<u8>, String> {
        let interface = FMaterialInterface {
            card_capture: expressions.contains("LumenCardBasePass("),
            scene_depth: expressions.contains("OpaqueDepth.Load("),
            sky_light: expressions.contains("SkyLightCubemap.SampleLevel("),
            scene_color: expressions.contains("SceneColorBuffer.Load2("),
            custom_depth: expressions.contains("CustomDepthTex.Load("),
            custom_stencil: expressions.contains("CustomStencilTex.Load("),
            translated_position: expressions.contains("SvPositionToResolvedTranslatedWorld"),
            tangent_space: expressions.contains("AssembleTangentToWorld("),
            separate_color: expressions.contains("Parameters.Color"),
            separate_extra_uv: expressions.contains("Parameters.ExtraUV"),
            textures,
        };
        let module = match self.signatures.entry(interface) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                link(&self.mount, interface)
                    .map_err(|e| format!("Link material interface: {e}"))?,
            ),
        };
        let (helpers, body) = expressions
            .split_once("// --- MAIN ---\n")
            .unwrap_or(("", expressions));
        let header = "\nvoid FPixelShaderInOut_MainPS(FVertexFactoryInterpolantsVSToPS Parameters, inout FPixelShaderIn In, inout FPixelShaderOut Out) {\n    FPixelMaterialInputs PixelMaterialInputs=(FPixelMaterialInputs)0;\n    ResolvedView=ResolveView();\n";
        let mut source = Vec::with_capacity(
            module.prefix.len() + helpers.len() + header.len() + body.len() + module.suffix.len(),
        );
        source.extend_from_slice(&module.prefix);
        source.extend_from_slice(helpers.as_bytes());
        source.extend_from_slice(header.as_bytes());
        source.extend_from_slice(body.as_bytes());
        source.extend_from_slice(&module.suffix);
        Ok(source)
    }
}

/// Link the native card material and capture routines without importing their source into Git.
fn link_card(
    source: &mut Vec<u8>,
    mount: &Path,
    common: &[u8],
    template: &[u8],
) -> Result<(), String> {
    let read = |stem: &str| {
        let path = native::source_file(mount, &format!("/Engine/Private/{stem}.ush"))
            .map_err(|e| format!("Mount card shader {stem}: {e}"))?;
        fs::read(&path).map_err(|e| format!("Read card dependency {}: {e}", path.display()))
    };
    let common = std::str::from_utf8(common).map_err(|e| format!("Decode card math: {e}"))?;
    let start = common
        .find("#define IsAndMakeFinite_Def(")
        .ok_or("Missing finite-vector macro")?;
    let end = common[start..]
        .find("IsAndMakeFinite_Def(float,")
        .ok_or("Missing finite-vector specializations")?;
    source.push(b'\n');
    source.extend_from_slice(&common.as_bytes()[start..start + end]);
    source.extend_from_slice(b"\nIsAndMakeFinite_Def(float3, bool3)\n");
    let brdf = read("BRDF").map_err(|e| format!("Card BRDF: {e}"))?;
    FShaderDefinitions::parse(&brdf)
        .map_err(|e| format!("Parse card BRDF: {e}"))?
        .append(source, &[("EnvBRDFApproxFullyRough", &["half3", "half3"])])
        .map_err(|e| format!("Link rough environment response: {e}"))?;
    let accessors =
        FShaderDefinitions::parse(template).map_err(|e| format!("Parse card inputs: {e}"))?;
    let shading = read("ShadingCommon").map_err(|e| format!("Load shading model IDs: {e}"))?;
    let constants =
        std::str::from_utf8(&shading).map_err(|e| format!("Decode shading model IDs: {e}"))?;
    for line in constants
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("#define SHADINGMODELID_"))
    {
        source.push(b'\n');
        source.extend_from_slice(line.as_bytes());
    }
    source.extend_from_slice(
        br#"
static float CardMaskThreshold;
// Supply the material instance threshold to the mounted mask accessor.
half GetMaterialOpacityMaskClipValue(){return CardMaskThreshold;}
"#,
    );
    accessors
        .append(
            source,
            &[
                ("GetMaterialMask", &["FPixelMaterialInputs"]),
                ("GetMaterialSubsurfaceDataRaw", &["FPixelMaterialInputs"]),
                ("GetMaterialSubsurfaceData", &["FPixelMaterialInputs"]),
            ],
        )
        .map_err(|e| format!("Bind masked and subsurface card data: {e}"))?;
    accessors
        .append(
            source,
            &[
                ("GetMaterialEmissiveRaw", &["FPixelMaterialInputs"]),
                ("GetMaterialShadingModel", &["FPixelMaterialInputs"]),
            ],
        )
        .map_err(|e| format!("Link card inputs: {e}"))?;
    source.push(b'\n');
    source.extend_from_slice(
        accessors
            .conditional("GetMaterialEmissive", &["FPixelMaterialInputs"])
            .map_err(|e| format!("Link capture emission: {e}"))?,
    );
    source.extend_from_slice(
        br#"
struct FMaterialPixelParameters {float3 WorldNormal;};
"#,
    );
    let material =
        read("Lumen/LumenCardMaterial").map_err(|e| format!("Load surface material: {e}"))?;
    let pass = read("Lumen/LumenCardBasePass").map_err(|e| format!("Load surface pass: {e}"))?;
    for (file, dependencies) in [
        (&material, &[][..]),
        (&pass, &["LumenCardMaterial.ush"][..]),
    ] {
        source.push(b'\n');
        let header = std::str::from_utf8(file).map_err(|e| format!("Decode card include: {e}"))?;
        let (_, body) = header
            .split_once("#pragma once")
            .or_else(|| header.split_once("#pragma  once"))
            .ok_or("Missing card include guard")?;
        source.extend_from_slice(
            minifier::standalone_body(body.as_bytes(), dependencies)
                .map_err(|e| format!("Resolve card shader dependencies: {e}"))?,
        );
    }
    Ok(())
}

/// Assemble the generated material interface and unmodified mounted pixel-output entry.
fn link(mount: &Path, interface: FMaterialInterface) -> Result<FLinkedMaterial, String> {
    let read = |file: &str| -> Result<Vec<u8>, String> {
        let path = native::source_file(mount, &format!("/Engine/Private/{file}.ush"))
            .map_err(|e| format!("Mount {file}: {e}"))?;
        fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))
    };
    let mut source = read("ShaderOutputCommon").map_err(|e| format!("Output definitions: {e}"))?;
    let common = read("Common").map_err(|e| format!("Material helpers: {e}"))?;
    let noise =
        read("RandomInterleavedGradientNoise").map_err(|e| format!("Read gradient noise: {e}"))?;
    FShaderDefinitions::parse(&noise)
        .map_err(|e| format!("Parse gradient noise: {e}"))?
        .append(
            &mut source,
            &[("InterleavedGradientNoise", &["float2", "float"])],
        )
        .map_err(|e| format!("Link gradient noise: {e}"))?;
    let packing = read("PackUnpack").map_err(|e| format!("Read packing helpers: {e}"))?;
    FShaderDefinitions::parse(&packing)
        .map_err(|e| format!("Parse packing helpers: {e}"))?
        .append(
            &mut source,
            &[
                ("IsNonZeroFast", &["float"]),
                ("DitherIfNonBlack", &["float", "float"]),
                ("DitherXbits", &["float", "float", "float"]),
            ],
        )
        .map_err(|e| format!("Link GBuffer dither: {e}"))?;
    let stereo = read("InstancedStereo").map_err(|e| format!("Stereo parameters: {e}"))?;
    for (header, names) in [
        (&common, ["FPixelShaderIn", "FPixelShaderOut"]),
        (&stereo, ["FStereoVSToPS", "FStereoPSInput"]),
    ] {
        let definitions =
            FShaderDefinitions::parse(header).map_err(|e| format!("Parse shader inputs: {e}"))?;
        for name in names {
            source.push(b'\n');
            source.extend_from_slice(
                definitions
                    .structure(name)
                    .map_err(|e| format!("Link {name}: {e}"))?,
            );
        }
    }
    if interface.card_capture {
        source.extend_from_slice(br#"
#define LWCToFloat(X) (X)
struct FViewBuffer { float3 Origin; float GameTime; float3 Forward; float RealTime; row_major float4x4 SVPositionToTranslatedWorld; uint StateFrameIndexMod8; row_major float4x4 TranslatedWorldToView; };
struct FMaterialView { float3 Origin; float GameTime; float3 Forward; float RealTime; row_major float4x4 SVPositionToTranslatedWorld; uint StateFrameIndexMod8; row_major float4x4 TranslatedWorldToView; row_major float4x4 WorldToClip; float4 ViewSizeAndInvSize; float4 BufferSizeAndInvSize; };
struct FCardPassParameters {float CachedLightingPreExposure; float PrimitiveDeterminantSign;};
cbuffer ViewParameters:register(b0){FViewBuffer View; FCardPassParameters LumenCardPass;};
static FMaterialView ResolvedView;
FMaterialView ResolveView(){ FMaterialView r=(FMaterialView)0; r.Origin=View.Origin; r.GameTime=View.GameTime; r.Forward=View.Forward; r.RealTime=View.RealTime; r.SVPositionToTranslatedWorld=View.SVPositionToTranslatedWorld; r.StateFrameIndexMod8=View.StateFrameIndexMod8; r.TranslatedWorldToView=View.TranslatedWorldToView; return r; }
"#);
    } else {
        source.extend_from_slice(br#"
#define LWCToFloat(X) (X)
struct FViewBuffer { float3 Origin; float GameTime; float3 Forward; float RealTime; row_major float4x4 SVPositionToTranslatedWorld; uint StateFrameIndexMod8; float PrimitiveDeterminantSign; };
cbuffer ViewParameters : register(b0) { FViewBuffer View; };
struct FMaterialView { float3 Origin; float GameTime; float3 Forward; float RealTime; row_major float4x4 SVPositionToTranslatedWorld; uint StateFrameIndexMod8; float PrimitiveDeterminantSign; row_major float4x4 WorldToClip; float4 ViewSizeAndInvSize; float4 BufferSizeAndInvSize; };
static FMaterialView ResolvedView;
FMaterialView ResolveView(){ FMaterialView r=(FMaterialView)0; r.Origin=View.Origin; r.GameTime=View.GameTime; r.Forward=View.Forward; r.RealTime=View.RealTime; r.SVPositionToTranslatedWorld=View.SVPositionToTranslatedWorld; r.StateFrameIndexMod8=View.StateFrameIndexMod8; r.PrimitiveDeterminantSign=View.PrimitiveDeterminantSign; return r; }
"#);
    }
    source.extend_from_slice(
        br#"
cbuffer MaterialParameters : register(b1) { float4 MaterialUniforms[1024]; };
"#,
    );
    source.extend_from_slice(
        FShaderDefinitions::parse(&stereo)
            .map_err(|e| format!("Parse view setup: {e}"))?
            .conditional("StereoSetupPS", &["FStereoPSInput"])
            .map_err(|e| format!("Link view setup: {e}"))?,
    );
    if interface.translated_position {
        source.push(b'\n');
        FShaderDefinitions::parse(&common)
            .map_err(|e| format!("Parse world position: {e}"))?
            .append(
                &mut source,
                &[("SvPositionToResolvedTranslatedWorld", &["float4"])],
            )
            .map_err(|e| format!("Link world position: {e}"))?;
    }
    let sampling = read("TextureSampleFunctions").map_err(|e| format!("Texture functions: {e}"))?;
    let define = std::str::from_utf8(&common)
        .map_err(|e| format!("Decode Common: {e}"))?
        .lines()
        .map(str::trim)
        .find(|s| s.split_whitespace().eq(["#define", "TS_FN(Name)", "Name"]))
        .ok_or("Missing texture naming macro")?;
    source.extend_from_slice(format!("\n{define}\n").as_bytes());
    source.extend_from_slice(
        minifier::texture_sample_2d(&sampling).map_err(|e| format!("Link sampler: {e}"))?,
    );
    if interface.card_capture {
        source.extend_from_slice(b"\nstruct FPixelMaterialInputs { float3 BaseColor; float Metallic; float Specular; float Roughness; float OpacityMask; float AmbientOcclusion; float3 EmissiveColor; uint ShadingModel; float4 Subsurface; };\n");
    } else {
        source.extend_from_slice(b"\nstruct FPixelMaterialInputs { float3 BaseColor; float Metallic; float Specular; float Roughness; float OpacityMask; float AmbientOcclusion; };\n");
    }
    let template = read("MaterialTemplate").map_err(|e| format!("Material template: {e}"))?;
    let accessors = FShaderDefinitions::parse(&template)
        .map_err(|e| format!("Parse material accessors: {e}"))?;
    source.push(b'\n');
    source.extend_from_slice(
        accessors
            .conditional("GetFloatFacingSign", &["FIsFrontFace"])
            .map_err(|e| format!("Link material facing sign: {e}"))?,
    );
    source.push(b'\n');
    source.extend_from_slice(
        accessors
            .conditional("GetMaterialAmbientOcclusionRaw", &["FPixelMaterialInputs"])
            .map_err(|e| format!("Material occlusion: {e}"))?,
    );
    source.push(b'\n');
    accessors
        .append(
            &mut source,
            &[
                ("GetMaterialAmbientOcclusion", &["FPixelMaterialInputs"]),
                ("GetMaterialMaskInputRaw", &["FPixelMaterialInputs"]),
                ("GetMaterialMetallicRaw", &["FPixelMaterialInputs"]),
                ("GetMaterialMetallic", &["FPixelMaterialInputs"]),
                ("GetMaterialSpecularRaw", &["FPixelMaterialInputs"]),
                ("GetMaterialSpecular", &["FPixelMaterialInputs"]),
                ("GetMaterialRoughnessRaw", &["FPixelMaterialInputs"]),
                ("GetMaterialBaseColorRaw", &["FPixelMaterialInputs"]),
                ("GetMaterialBaseColor", &["FPixelMaterialInputs"]),
            ],
        )
        .map_err(|e| format!("Link base color: {e}"))?;
    source.push(b'\n');
    source.extend_from_slice(
        accessors
            .conditional("GetMaterialRoughness", &["FPixelMaterialInputs"])
            .map_err(|e| format!("Roughness: {e}"))?,
    );
    if interface.tangent_space {
        accessors
            .append(
                &mut source,
                &[("AssembleTangentToWorld", &["half3", "half4"])],
            )
            .map_err(|e| format!("Link tangent basis: {e}"))?;
    }
    let deferred = read("DeferredShadingCommon").map_err(|e| format!("Deferred functions: {e}"))?;
    FShaderDefinitions::parse(&deferred)
        .map_err(|e| format!("Parse normal helpers: {e}"))?
        .append(
            &mut source,
            &[("EncodeNormal", &["float3"]), ("DecodeNormal", &["float3"])],
        )
        .map_err(|e| format!("Normal encoding: {e}"))?;
    let octahedron =
        read("OctahedralCommon").map_err(|e| format!("Load octahedral encoding: {e}"))?;
    FShaderDefinitions::parse(&octahedron)
        .map_err(|e| format!("Parse octahedral functions: {e}"))?
        .append(&mut source, &[("UnitVectorToOctahedron", &["float3"])])
        .map_err(|e| format!("Link hair normal encoding: {e}"))?;
    source.push(b'\n');
    source.extend_from_slice(
        FShaderDefinitions::parse(&common)
            .map_err(|e| format!("Parse normal map: {e}"))?
            .conditional("UnpackNormalMap", &["MaterialFloat4"])
            .map_err(|e| format!("Unpack normal: {e}"))?,
    );
    if interface.card_capture {
        link_card(&mut source, mount, &common, &template)
            .map_err(|e| format!("Link Lumen capture: {e}"))?;
    }
    if interface.scene_depth {
        source.extend_from_slice(
            format!(
                "\nTexture2D<float> OpaqueDepth : register(t{});",
                interface.textures
            )
            .as_bytes(),
        );
    }
    let mut extra_slot = interface.textures + usize::from(interface.scene_depth);
    if interface.sky_light {
        source.extend_from_slice(
            format!("\nTextureCube SkyLightCubemap : register(t{extra_slot});").as_bytes(),
        );
        extra_slot += 1;
    }
    if interface.scene_color {
        source.extend_from_slice(
            format!("\nByteAddressBuffer SceneColorBuffer : register(t{extra_slot});").as_bytes(),
        );
        extra_slot += 1;
    }
    if interface.custom_depth {
        source.extend_from_slice(
            format!("\nTexture2D<float> CustomDepthTex : register(t{extra_slot});").as_bytes(),
        );
        extra_slot += 1;
    }
    if interface.custom_stencil {
        source.extend_from_slice(
            format!("\nTexture2D<uint2> CustomStencilTex : register(t{extra_slot});").as_bytes(),
        );
    }
    for index in 0..interface.textures {
        source.extend_from_slice(
            format!("\nTexture2D MaterialTexture{index} : register(t{index});").as_bytes(),
        );
    }
    let mut extras = String::new();
    let mut texcoord = 3usize;
    if interface.separate_color {
        extras.push_str(&format!("    float4 Color : TEXCOORD{texcoord};\n"));
        texcoord += 1;
    }
    if interface.separate_extra_uv {
        extras.push_str(&format!("    float4 ExtraUV : TEXCOORD{texcoord};\n"));
    }
    source.extend_from_slice(
        format!(
            "\nstruct FVertexFactoryInterpolantsVSToPS {{\n    float2 UV : TEXCOORD0;\n    float4 Position : TEXCOORD1;\n    float4 Normal : TEXCOORD2;\n{extras}}};\nSamplerState MaterialSampler : register(s0);\n\n"
        )
        .as_bytes(),
    );
    let prefix = source;
    let mut source = Vec::new();
    source.extend_from_slice(b"\n}\n");
    let wrapper =
        read("PixelShaderOutputCommon").map_err(|e| format!("Pixel shader wrapper: {e}"))?;
    source.extend_from_slice(
        minifier::standalone_body(&wrapper, &["ShaderOutputCommon.ush"])
            .map_err(|e| format!("MainPS entry: {e}"))?,
    );
    Ok(FLinkedMaterial {
        prefix,
        suffix: source,
    })
}

/// Compile a standalone permutation without retaining its mount.
pub fn gbuffer_shader(expressions: &str, textures: usize) -> Result<Vec<u8>, String> {
    FMaterialShaderCompiler::default()
        .compile(expressions, textures)
        .map_err(|e| format!("Standalone GBuffer: {e}"))
}

impl FMaterialShaderCompiler {
    /// Cache linked signatures within the lifetime of the active material map.
    pub fn compile(&mut self, expressions: &str, textures: usize) -> Result<Vec<u8>, String> {
        if self.session.is_none() {
            self.session =
                Some(FCompilerSession::new().map_err(|e| format!("Open material compiler: {e}"))?);
        }
        let session = self
            .session
            .as_mut()
            .ok_or("No material compiler session")?;
        let source = session
            .assemble(expressions, textures)
            .map_err(|e| format!("Assemble material: {e}"))?;
        let mut key = session.key.clone();
        let mut args = vec![
            "-HV",
            "2021",
            "-T",
            "ps_6_0",
            "-E",
            "MainPS",
            "-Ges",
            "-WX",
            "-DPIXELSHADER=1",
            "-DMaterialFloat4=float4",
            "-DMaterialFloat3=float3",
            "-DMaterialFloat2=float2",
            "-DMaterialFloat=float",
            "-DMaterialFloat3x3=float3x3",
            "-DMaterialFloat4x4=float4x4",
            "-DPIXELSHADEROUTPUT_MRT0=1",
            "-DPIXELSHADEROUTPUT_INTERPOLANTS=1",
            "-DSUBSTRATE_TOP_LAYER_TYPE=uint",
            "-DOPTIONAL_OutDepthConservative=",
            "-DINPUT_POSITION_QUALIFIERS=",
            "-DOPTIONAL_IsFrontFace=, in bool bIsFrontFace : SV_IsFrontFace",
            "-DFIsFrontFace=bool",
        ];
        if expressions.contains("LumenCardBasePass(") {
            args.extend(["-DPIXELSHADEROUTPUT_MRT1=1", "-DPIXELSHADEROUTPUT_MRT2=1"]);
            for (model, define) in [
                ("SUBSURFACE", "-DMATERIAL_SHADINGMODEL_SUBSURFACE=1"),
                (
                    "TWOSIDED_FOLIAGE",
                    "-DMATERIAL_SHADINGMODEL_TWOSIDED_FOLIAGE=1",
                ),
                ("HAIR", "-DMATERIAL_SHADINGMODEL_HAIR=1"),
                ("CLOTH", "-DMATERIAL_SHADINGMODEL_CLOTH=1"),
            ] {
                if expressions.contains(&format!(
                    "PixelMaterialInputs.ShadingModel=SHADINGMODELID_{model};"
                )) {
                    args.push(define);
                }
            }
            if expressions.contains("CardMaskThreshold=") {
                args.push("-DMATERIALBLENDING_MASKED=1");
            }
        } else if expressions.contains("Out.MRT[3]") {
            args.extend([
                "-DPIXELSHADEROUTPUT_MRT1=1",
                "-DPIXELSHADEROUTPUT_MRT2=1",
                "-DPIXELSHADEROUTPUT_MRT3=1",
                "-DPIXELSHADEROUTPUT_MRT4=1",
                "-DPIXELSHADEROUTPUT_MRT5=1",
            ]);
        }
        args.extend_from_slice(FGlobalShader::simple_element_color_mask().defines);
        key.append(&source);
        for arg in &args {
            key.append(arg.as_bytes())
        }
        let id = key.signature(&[]);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../../Intermediate/Shaders/D3D12/Materials")
            .join(format!(
                "{:032x}",
                u128::from_le_bytes(std::array::from_fn(|i| id[i]))
            ));
        let output = dir.join("GBuffer.dxil");
        if key
            .matches(&output)
            .map_err(|e| format!("Check GBuffer: {e}"))?
        {
            return fs::read(output).map_err(|e| format!("Read cached GBuffer: {e}"));
        }
        let (bytes, _) = native::run(&session.dxc, &session.mount, &source, &args, Vec::new())
            .map_err(|e| format!("Compile GBuffer: {e}"))?;
        fs::create_dir_all(&dir).map_err(|e| format!("Create material cache: {e}"))?;
        fs::write(&output, &bytes).map_err(|e| format!("Write GBuffer: {e}"))?;
        key.save(&output)
            .map_err(|e| format!("Save GBuffer key: {e}"))?;
        Ok(bytes)
    }

    /// Compile a view-dependent SimpleElement-compatible material vertex shader via DXC.
    pub fn compile_vertex(&mut self, source: &str) -> Result<Vec<u8>, String> {
        if self.session.is_none() {
            self.session =
                Some(FCompilerSession::new().map_err(|e| format!("Open material compiler: {e}"))?);
        }
        let session = self
            .session
            .as_mut()
            .ok_or("No material compiler session")?;
        let args = [
            "-HV",
            "2021",
            "-T",
            "vs_6_0",
            "-E",
            "Main",
            "-Ges",
            "-WX",
            "-DVERTEXSHADER=1",
            "-Zpr",
        ];
        let mut key = session.key.clone();
        key.append(source.as_bytes());
        for arg in args {
            key.append(arg.as_bytes());
        }
        let id = key.signature(&[]);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../../Intermediate/Shaders/D3D12/Materials")
            .join(format!(
                "{:032x}",
                u128::from_le_bytes(std::array::from_fn(|i| id[i]))
            ));
        let output = dir.join("Vertex.dxil");
        if key
            .matches(&output)
            .map_err(|e| format!("Check vertex DXIL: {e}"))?
        {
            return fs::read(output).map_err(|e| format!("Read vertex DXIL: {e}"));
        }
        let (bytes, _) = native::run(
            &session.dxc,
            &session.mount,
            source.as_bytes(),
            &args,
            Vec::new(),
        )
        .map_err(|e| format!("Compile material vertex shader: {e}"))?;
        fs::create_dir_all(&dir).map_err(|e| format!("Create vertex cache: {e}"))?;
        fs::write(&output, &bytes).map_err(|e| format!("Write vertex DXIL: {e}"))?;
        key.save(&output)
            .map_err(|e| format!("Save vertex DXIL key: {e}"))?;
        Ok(bytes)
    }
}
