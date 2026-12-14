use super::{FGlobalShader, compiler_inputs, native};
use shader_compiler_common::minifier::{self, FShaderDefinitions};
use std::{fs, path::Path};

/// Assemble the generated material interface and unmodified mounted pixel-output entry.
fn link(mount: &Path, expressions: &str, textures: usize) -> Result<Vec<u8>, String> {
    let read = |file: &str| -> Result<Vec<u8>, String> {
        let path = native::source_file(mount, &format!("/Engine/Private/{file}.ush"))
            .map_err(|e| format!("Mount {file}: {e}"))?;
        fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))
    };
    let mut source = read("ShaderOutputCommon").map_err(|e| format!("Output definitions: {e}"))?;
    let common = read("Common").map_err(|e| format!("Material helpers: {e}"))?;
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
    source.extend_from_slice(
        br#"
struct FMaterialView { float3 Origin; float GameTime; float3 Forward; float RealTime; row_major float4x4 SVPositionToTranslatedWorld; };
cbuffer ViewParameters : register(b0) { FMaterialView View; };
static FMaterialView ResolvedView;
FMaterialView ResolveView(){return View;}
"#,
    );
    source.extend_from_slice(
        FShaderDefinitions::parse(&stereo)
            .map_err(|e| format!("Parse view setup: {e}"))?
            .conditional("StereoSetupPS", &["FStereoPSInput"])
            .map_err(|e| format!("Link view setup: {e}"))?,
    );
    if expressions.contains("SvPositionToResolvedTranslatedWorld") {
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
    source.extend_from_slice(b"\nstruct FPixelMaterialInputs { float3 BaseColor; float Metallic; float Specular; float Roughness; float OpacityMask; float AmbientOcclusion; };\n");
    let template = read("MaterialTemplate").map_err(|e| format!("Material template: {e}"))?;
    let accessors = FShaderDefinitions::parse(&template)
        .map_err(|e| format!("Parse material accessors: {e}"))?;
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
    if expressions.contains("AssembleTangentToWorld(") {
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
    source.push(b'\n');
    source.extend_from_slice(
        FShaderDefinitions::parse(&common)
            .map_err(|e| format!("Parse normal map: {e}"))?
            .conditional("UnpackNormalMap", &["MaterialFloat4"])
            .map_err(|e| format!("Unpack normal: {e}"))?,
    );
    for index in 0..textures {
        source.extend_from_slice(
            format!("\nTexture2D MaterialTexture{index} : register(t{index});").as_bytes(),
        );
    }
    source.extend_from_slice(br#"
struct FVertexFactoryInterpolantsVSToPS {
    float2 UV : TEXCOORD0;
    float4 Position : TEXCOORD1;
    float4 Normal : TEXCOORD2;
};
SamplerState MaterialSampler : register(s0);

void FPixelShaderInOut_MainPS(FVertexFactoryInterpolantsVSToPS Parameters, inout FPixelShaderIn In, inout FPixelShaderOut Out) {
    FPixelMaterialInputs PixelMaterialInputs=(FPixelMaterialInputs)0;
"#);
    source.extend_from_slice(expressions.as_bytes());
    source.extend_from_slice(b"\n}\n");
    let wrapper =
        read("PixelShaderOutputCommon").map_err(|e| format!("Pixel shader wrapper: {e}"))?;
    source.extend_from_slice(
        minifier::standalone_body(&wrapper, &["ShaderOutputCommon.ush"])
            .map_err(|e| format!("MainPS entry: {e}"))?,
    );
    Ok(source)
}

/// Compile a generated material permutation keyed by the mounted dependencies and the DXC binary.
pub fn gbuffer_shader(expressions: &str, textures: usize) -> Result<Vec<u8>, String> {
    let mount = FGlobalShader::external_root()
        .ok_or("Missing engine shader directory")?
        .canonicalize()
        .map_err(|e| format!("Resolve material shader directory: {e}"))?;
    let source = link(&mount, expressions, textures).map_err(|e| format!("Link GBuffer: {e}"))?;
    let (dxc, mut key) = compiler_inputs().map_err(|e| format!("Identify DXC: {e}"))?;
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
        "-DMaterialFloat2=float2",
        "-DMaterialFloat=float",
        "-DPIXELSHADEROUTPUT_MRT0=1",
        "-DPIXELSHADEROUTPUT_INTERPOLANTS=1",
        "-DSUBSTRATE_TOP_LAYER_TYPE=uint",
        "-DOPTIONAL_OutDepthConservative=",
        "-DINPUT_POSITION_QUALIFIERS=",
        "-DOPTIONAL_IsFrontFace=, in bool bIsFrontFace : SV_IsFrontFace",
    ];
    if expressions.contains("Out.MRT[3]") {
        args.extend([
            "-DPIXELSHADEROUTPUT_MRT1=1",
            "-DPIXELSHADEROUTPUT_MRT2=1",
            "-DPIXELSHADEROUTPUT_MRT3=1",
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
    let (bytes, _) = native::run(&dxc, &mount, &source, &args, Vec::new())
        .map_err(|e| format!("Compile GBuffer: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("Create material cache: {e}"))?;
    fs::write(&output, &bytes).map_err(|e| format!("Write GBuffer: {e}"))?;
    key.save(&output)
        .map_err(|e| format!("Save GBuffer key: {e}"))?;
    Ok(bytes)
}
