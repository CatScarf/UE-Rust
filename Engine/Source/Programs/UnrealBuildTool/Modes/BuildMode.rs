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
        if manifest.starts_with(category) {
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

/// Let Cargo resolve transitive module dependencies for the selected roots.
pub fn compile(target: Target, release: bool) -> Outcome<()> {
    shader_format_d3d::compile(&root()).map_err(|e| format!("Shader build failed: {e}"))?;
    let names = packages(target).map_err(|e| format!("Failed to plan {target:?}: {e}"))?;
    let mut args = vec!["build"];
    if release {
        args.push("--release");
    }
    for name in &names {
        args.extend(["--package", name]);
    }
    cargo(&args)
}

/// Build and run one application, preserving application arguments verbatim.
pub fn launch(target: Target, release: bool, forwarded: &[String]) -> Outcome<()> {
    shader_format_d3d::compile(&root()).map_err(|e| format!("Launch shader build failed: {e}"))?;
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

/// Stop at the first failed acceptance gate.
pub fn verify() -> Outcome<()> {
    cargo(&["fmt", "--all", "--", "--check"]).map_err(|e| format!("Formatting failed: {e}"))?;
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--",
        "-D",
        "warnings",
    ])
    .map_err(|e| format!("Linting failed: {e}"))?;
    audit::workspace(&root()).map_err(|e| format!("Compliance audit failed: {e}"))?;
    compile(Target::All, false).map_err(|e| format!("Workspace build failed: {e}"))?;
    crate::test_mode::run(crate::Suite::Fast)
}
