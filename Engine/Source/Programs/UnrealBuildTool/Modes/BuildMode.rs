use crate::{Outcome, Target, audit, root};
use serde_json::Value;
use std::{env, path::Path, process::Command};

/// Use the same Cargo toolchain that started this tool.
fn command(args: &[&str]) -> Command {
    let mut cmd = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.current_dir(root()).args(args);
    cmd
}

/// Run Cargo with inherited diagnostics and preserve the failed command.
pub fn cargo(args: &[&str]) -> Outcome<()> {
    let label = format!("cargo {}", args.join(" "));
    eprintln!("> {label}");
    let status = command(args)
        .status()
        .map_err(|e| format!("Failed to start {label}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{label} exited with {status}"))
    }
}

/// Read Cargo's machine-readable stream while forwarding diagnostics.
pub fn messages(args: &[&str]) -> Outcome<Vec<Value>> {
    let label = format!("cargo {}", args.join(" "));
    let out = command(args)
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("Failed to start {label}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{label} exited with {}", out.status));
    }
    out.stdout
        .split(|b| *b == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_slice(line).map_err(|e| format!("Invalid JSON from {label}: {e}"))
        })
        .collect()
}

/// Select real workspace packages by their UE source category.
fn packages(target: Target) -> Outcome<Vec<String>> {
    let metadata = messages(&["metadata", "--no-deps", "--format-version", "1"])
        .map_err(|e| format!("Failed to discover build targets: {e}"))?;
    let info = metadata.first().ok_or("Missing workspace metadata")?;
    let base = Path::new(
        info["workspace_root"]
            .as_str()
            .ok_or("Missing workspace root")?,
    )
    .join("Engine/Source");
    let mut selected = Vec::new();
    for package in info["packages"]
        .as_array()
        .ok_or("Missing workspace packages")?
    {
        let manifest = Path::new(
            package["manifest_path"]
                .as_str()
                .ok_or("Missing manifest path")?,
        );
        let category = match target {
            Target::Runtime => base.join("Runtime"),
            Target::Editor => base.join("Editor"),
            Target::All => base.clone(),
        };
        if manifest.starts_with(category)
            && !manifest.starts_with(base.join("Programs/UnrealBuildTool"))
        {
            selected.push(
                package["name"]
                    .as_str()
                    .ok_or("Missing package name")?
                    .to_owned(),
            );
        }
    }
    if selected.is_empty() {
        return Err(format!(
            "No {target:?} packages registered under {}",
            base.display()
        ));
    }
    Ok(selected)
}

/// Resolve optional editor material inputs from the same mount as the shader library.
fn editor_material() -> Outcome<Option<String>> {
    let Some(engine) = env::var_os("UE_SHADER_ROOT")
        .and_then(|p| Path::new(&p).parent().map(Path::to_owned))
        .or_else(|| env::var_os("UE_ENGINE_DIR").map(std::path::PathBuf::from))
    else {
        return Ok(None);
    };
    let content = engine.join("Content");
    let file = content.join("EngineMaterials/GizmoMaterial.uasset");
    if !file
        .try_exists()
        .map_err(|e| format!("Check editor material: {e}"))?
    {
        return Ok(None);
    }
    let mounts = game_project_generation::UTemplateProjectDefs::read(&content)
        .map_err(|e| format!("Mount editor content: {e}"))?;
    let program = ue_engine::material_input::FMaterialGraph::editor_program(&file, |name| {
        mounts
            .resolve(name)
            .map_err(|e| format!("Resolve editor input {name}: {e}"))
    })
    .map_err(|e| format!("Read arrow material: {e}"))?;
    program
        .editor_emissive("GizmoColor")
        .map(Some)
        .map_err(|e| format!("Lower arrow material: {e}"))
}

/// Compile mounted global shaders together with editor-specific permutations.
pub fn shaders() -> Outcome<()> {
    let material = editor_material().map_err(|e| format!("Prepare editor shader inputs: {e}"))?;
    shader_format_d3d::compile(&root(), material.as_deref())
        .map_err(|e| format!("Compile shader set: {e}"))
}

/// Let Cargo resolve transitive module dependencies for the selected roots.
pub fn compile(target: Target, release: bool) -> Outcome<()> {
    shaders().map_err(|e| format!("Shader build failed: {e}"))?;
    let names = packages(target).map_err(|e| format!("Failed to plan {target:?}: {e}"))?;
    let mut args = vec!["build"];
    if release {
        args.push("--release");
    }
    for name in &names {
        args.extend(["--package", name]);
    }
    cargo(&args).map_err(|e| format!("{target:?} compilation failed: {e}"))
}

/// Build and run one application, preserving application arguments verbatim.
pub fn launch(target: Target, release: bool, forwarded: &[String]) -> Outcome<()> {
    shaders().map_err(|e| format!("Launch shader build failed: {e}"))?;
    let bin = match target {
        Target::Editor => "UnrealEditor",
        Target::Runtime => "UnrealGame",
        Target::All => return Err("Expected a single executable".into()),
    };
    let mut args = vec!["run", "--bin", bin];
    if release {
        args.push("--release");
    }
    args.push("--");
    args.extend(forwarded.iter().map(String::as_str));
    cargo(&args)
}

/// Record the wall time of every attempted gate, including failures.
fn stage(name: &str, run: impl FnOnce() -> Outcome<()>) -> Outcome<()> {
    let start = std::time::Instant::now();
    let result = run();
    eprintln!("[verify] {name} {:.3}s", start.elapsed().as_secs_f64());
    result.map_err(|e| format!("{name} failed: {e}"))
}

/// Verify one optimized dependency graph and fail on the first rejected gate.
pub fn verify() -> Outcome<()> {
    stage("total", || {
        stage("format", || cargo(&["fmt", "--all", "--", "--check"]))?;
        stage("clippy", || {
            cargo(&[
                "clippy",
                "--release",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--",
                "-D",
                "warnings",
            ])
        })?;
        stage("audit", || audit::workspace(&root()))?;
        stage("build", || compile(Target::All, true))?;
        stage("test", || crate::test_mode::run(crate::Suite::Fast))
    })
}
