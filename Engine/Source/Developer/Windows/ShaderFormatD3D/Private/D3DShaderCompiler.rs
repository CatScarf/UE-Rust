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

/// Compile global shader permutations with embedded D3D12 root signatures.
pub fn compile(root: &Path) -> Result<(), String> {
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
    if let Some(mount) = FGlobalShader::external_root() {
        native::compile(root, &mount, &dxc, &compiler_key)
            .map_err(|e| format!("External UE shader build failed: {e}"))?;
    }
    for shader in FGlobalShader::scene() {
        let source = resolve(root, shader.source)
            .map_err(|e| format!("Failed to resolve scene pass: {e}"))?;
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
        let output = shader.output(root);
        let args = [
            "-WX",
            "-Ges",
            "-T",
            shader.profile,
            "-E",
            shader.entry,
            "-Fo",
        ];
        let mut key = compiler_key.clone();
        for arg in args {
            key.append(arg.as_bytes());
        }
        for input in [
            &source, &common, &material, &brdf, &selection, &tonemap, &probes, &filter,
        ] {
            key.file(input)
                .map_err(|e| format!("Failed to fingerprint {}: {e}", shader.entry))?;
        }
        if key
            .matches(&output)
            .map_err(|e| format!("Failed to check {}: {e}", shader.entry))?
        {
            continue;
        }
        fs::create_dir_all(output.parent().ok_or("Invalid shader directory")?)
            .map_err(|e| format!("Shader output directory failed: {e}"))?;
        let status = Command::new(&dxc)
            .args(args)
            .arg(&output)
            .arg(&source)
            .status()
            .map_err(|e| format!("Failed to start {}: {e}", dxc.display()))?;
        if !status.success() {
            return Err(format!("DXC failed for {} with {status}", shader.entry));
        }
        key.save(&output)
            .map_err(|e| format!("Shader cache write failed for {}: {e}", shader.entry))?;
    }
    Ok(())
}
