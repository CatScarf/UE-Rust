use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process,
};

const LINKER: &str = "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER";

/// Prefer an explicit linker, then probe PATH and Cargo's active Windows toolchain.
fn linker(cargo: &Path) -> Option<PathBuf> {
    if !cfg!(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc"
    )) || env::var_os(LINKER).is_some()
    {
        return None;
    }
    let paths = env::var_os("PATH").unwrap_or_default();
    for exe in ["lld-link.exe", "rust-lld.exe"] {
        if let Some(path) = env::split_paths(&paths)
            .filter(|p| p.is_absolute())
            .map(|p| p.join(exe))
            .find(|p| p.is_file())
        {
            return Some(path);
        }
    }
    if let Some(path) = env::var_os("ProgramFiles")
        .map(|p| {
            PathBuf::from(p)
                .join("LLVM")
                .join("bin")
                .join("lld-link.exe")
        })
        .filter(|p| p.is_file())
    {
        return Some(path);
    }
    let bin = cargo
        .parent()?
        .parent()?
        .join("lib")
        .join("rustlib")
        .join("x86_64-pc-windows-msvc")
        .join("bin");
    // Cargo fingerprints the literal linker path, including Windows directory separators.
    [
        bin.join("rust-lld.exe"),
        bin.join("gcc-ld").join("lld-link.exe"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Establish a consistent linker before Cargo builds any shared dependency.
fn dispatch(args: Vec<OsString>) -> Result<(), String> {
    let cargo = PathBuf::from(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    let mut cmd = process::Command::new(&cargo);
    if let Some(path) = linker(&cargo) {
        cmd.env(LINKER, &path);
        if args.first().is_some_and(|s| s == "verify") {
            eprintln!("Linker: {}", path.display());
        }
    }
    if args.len() == 1 && args[0] == "fmt" {
        cmd.args(["fmt", "--all"]);
    } else {
        cmd.args([
            "run",
            "--quiet",
            "--release",
            "--package",
            "ubt-modes",
            "--",
        ])
        .args(args);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("Failed to launch the build tool: {e}"))?;
    if !status.success() {
        return Err(format!("Build tool exited with {status}"));
    }
    Ok(())
}

/// Launch UBT without linking the editor dependency graph into the bootstrap.
fn main() -> process::ExitCode {
    match dispatch(env::args_os().skip(1).collect()) {
        Ok(()) => process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ubt: {e}");
            process::ExitCode::FAILURE
        }
    }
}
