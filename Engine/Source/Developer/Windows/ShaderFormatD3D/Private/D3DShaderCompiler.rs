#[path = "D3DShaderCompilerDXC.rs"]
mod native;
use render_core::global::FGlobalShader;
use shader_compiler_common::{FShaderCompilerInput, resolve};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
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
        library.as_deref(),
    )
    .map_err(|e| format!("Compile material permutation: {e}"))?;
    fs::read(&output).map_err(|e| format!("Read {}: {e}", output.display()))
}

/// Compile global shader permutations with embedded D3D12 root signatures.
pub fn compile(root: &Path) -> Result<(), String> {
    let (dxc, compiler_key) =
        compiler_inputs().map_err(|e| format!("Global compiler inputs: {e}"))?;
    let external = FGlobalShader::external_root();
    if let Some(mount) = &external {
        for shader in [
            FGlobalShader::wide_resolve_vertex(),
            FGlobalShader::visibility_clear(),
            FGlobalShader::clear_structured(),
            FGlobalShader::clear_structured_uint4(),
        ] {
            native::compile(root, mount, &dxc, &compiler_key, &shader)
                .map_err(|e| format!("External UE shader {} failed: {e}", shader.entry))?;
        }
    }
    let library = external
        .as_deref()
        .map(scene_library)
        .transpose()
        .map_err(|e| format!("Global lighting library: {e}"))?;
    for shader in FGlobalShader::scene() {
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
            library.as_deref(),
        )
        .map_err(|e| format!("Compile global stage: {e}"))?;
    }
    Ok(())
}

/// Build the scene library from the mounted color header and exact UE lighting overloads.
fn scene_library(root: &Path) -> Result<Vec<u8>, String> {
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
    let common =
        read("/Engine/Private/Common.ush").map_err(|e| format!("Load math functions: {e}"))?;
    let brdf = read("/Engine/Private/BRDF.ush").map_err(|e| format!("Load BRDF: {e}"))?;
    for (source, name, types) in [
        (&common, "Pow4", &["float"][..]),
        (&common, "Pow5", &["float"][..]),
        (&brdf, "D_GGX", &["float", "float"][..]),
        (&brdf, "Vis_SmithJoint", &["float", "float", "float"][..]),
        (&brdf, "F_Schlick", &["float3", "float"][..]),
        (&brdf, "EnvBRDFApproxLazarov", &["half", "half"][..]),
        (&brdf, "EnvBRDFApprox", &["half3", "half", "half"][..]),
    ] {
        let definition = shader_compiler_common::minifier::overload(source, name, types)
            .map_err(|e| format!("Select lighting function {name}: {e}"))?;
        bytes.push(b'\n');
        bytes.extend_from_slice(definition);
    }
    bytes.push(b'\n');
    Ok(bytes)
}

/// Resolve dependencies and compile one DXIL entry with optional generated material code.
fn compile_stage(
    root: &Path,
    dxc: &Path,
    compiler_key: &FShaderCompilerInput,
    shader: FGlobalShader,
    output: &Path,
    material_code: Option<&str>,
    library: Option<&[u8]>,
) -> Result<(), String> {
    let source =
        resolve(root, shader.source).map_err(|e| format!("Failed to resolve scene pass: {e}"))?;
    let common = resolve(root, "/Engine/Private/RayTracing/RayTracingCommon.ush")
        .map_err(|e| format!("Invalid common include: {e}"))?;
    let material = resolve(root, "/Engine/Private/MaterialTemplate.ush")
        .map_err(|e| format!("Material include failed: {e}"))?;
    let selection = resolve(root, "/Engine/Private/PostProcessSelectionOutline.usf")
        .map_err(|e| format!("Selection shader failed: {e}"))?;
    let filter = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeFiltering.usf")
        .map_err(|e| format!("Probe filter include failed: {e}"))?;
    let probes = resolve(root, "/Engine/Private/Lumen/LumenScreenProbeGather.usf")
        .map_err(|e| format!("Screen probe include failed: {e}"))?;
    let tonemap = resolve(root, "/Engine/Private/TonemapCommon.ush")
        .map_err(|e| format!("Tone mapping include failed: {e}"))?;
    let brdf = resolve(root, "/Engine/Private/BRDF.ush")
        .map_err(|e| format!("BRDF include failed: {e}"))?;

    let mut args = Vec::new();
    if library.is_some() {
        args.extend([
            "-HV",
            "2021",
            "-DUE_EXTERNAL_GAMMA=1",
            "-DUE_EXTERNAL_BRDF=1",
            "-DPI=3.14159265358979323846",
            "-DPLATFORM_PREFER_SRGB_BRANCH=1",
        ]);
    }
    args.extend(["-WX", "-Ges", "-T", shader.profile, "-E", shader.entry]);
    let mut key = compiler_key.clone();
    if let Some(bytes) = library {
        key.append(bytes);
    }
    for arg in &args {
        key.append(arg.as_bytes());
    }
    for define in shader.defines {
        key.append(define.as_bytes());
    }
    for input in [
        &source, &common, &material, &brdf, &selection, &tonemap, &probes, &filter,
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
    if let Some(library) = library {
        let input = format!(
            "#include \"/Engine/Generated/Lighting.ush\"\n#include \"{}\"\n",
            shader.source
        );
        let local = root
            .join("Engine/Shaders")
            .canonicalize()
            .map_err(|e| format!("Resolve local shader directory: {e}"))?;
        let mut generated = vec![("/Engine/Generated/Lighting.ush".into(), library.to_vec())];
        args.extend_from_slice(shader.defines);
        if let Some(code) = material_code {
            args.push("-DCOMPILED_MATERIAL=1");
            generated.push((
                "/Engine/Private/RayTracing/GeneratedMaterial.ush".into(),
                code.as_bytes().to_vec(),
            ));
        }
        let (bytes, _) = native::run(dxc, &local, input.as_bytes(), &args, generated)
            .map_err(|e| format!("Compile mounted lighting {}: {e}", shader.entry))?;
        fs::write(output, bytes).map_err(|e| format!("Write scene DXIL: {e}"))?;
    } else {
        let mut command = Command::new(dxc);
        if let Some(code) = material_code {
            let dir = output.parent().ok_or("Missing material output directory")?;
            fs::write(dir.join("GeneratedMaterial.ush"), code)
                .map_err(|e| format!("Write material code: {e}"))?;
            command.args(["-D", "COMPILED_MATERIAL=1", "-I"]).arg(dir);
        }
        let status = command
            .args(shader.defines)
            .args(args)
            .arg("-Fo")
            .arg(output)
            .arg(&source)
            .status()
            .map_err(|e| format!("Failed to start {}: {e}", dxc.display()))?;
        if !status.success() {
            return Err(format!("DXC failed for {} with {status}", shader.entry));
        }
    }
    key.save(output)
        .map_err(|e| format!("Shader cache write failed for {}: {e}", shader.entry))?;
    Ok(())
}
