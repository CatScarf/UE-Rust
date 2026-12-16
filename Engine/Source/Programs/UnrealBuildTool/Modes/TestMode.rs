use crate::{Outcome, Suite, build, root};
use std::{
    process::Command,
    time::{Duration, Instant},
};

/// Apply strict upper bounds without rounding elapsed time.
pub fn budget(label: &str, elapsed: Duration, limit: Duration) -> Outcome<()> {
    if elapsed >= limit {
        Err(format!(
            "{label} took {elapsed:?}, limit is below {limit:?}"
        ))
    } else {
        Ok(())
    }
}

/// Compile before measuring the complete process lifetime, including startup.
pub fn run(suite: Suite) -> Outcome<()> {
    execute(suite, &[]).map_err(|e| format!("Run {suite:?}: {e}"))
}

/// Forward benchmark inputs to the test binary without exposing them to Cargo.
pub fn execute(suite: Suite, params: &[String]) -> Outcome<()> {
    if suite == Suite::Fast {
        build::cargo(&["test", "--release", "-p", "render-graph-contracts", "--doc"])
            .map_err(|e| format!("Compile lifetime contracts: {e}"))?;
    }
    let name = if suite == Suite::Performance {
        "performance"
    } else if suite == Suite::Visual {
        "visual"
    } else {
        "fast"
    };
    let mut args = vec![
        "test",
        "--release",
        "-p",
        "ue-tests",
        "--no-run",
        "--message-format=json-render-diagnostics",
        "--test",
        name,
    ];
    if matches!(suite, Suite::Visual | Suite::Performance) {
        shader_format_d3d::compile(&root())
            .map_err(|e| format!("Visual shader build failed: {e}"))?;
        args.extend([
            "--features",
            if suite == Suite::Performance {
                "performance"
            } else {
                "visual"
            },
        ]);
    }
    let messages = build::messages(&args).map_err(|e| format!("Failed to compile tests: {e}"))?;
    let start = Instant::now();
    let path = messages
        .iter()
        .find(|m| m["target"]["name"] == name && m["executable"].is_string())
        .and_then(|m| m["executable"].as_str())
        .ok_or_else(|| format!("Missing {name} harness"))?;
    let mut command = Command::new(path);
    command.args(params);
    match suite {
        Suite::Unit => {
            command.arg("--unit");
        }
        Suite::Integration => {
            command.arg("--integration");
        }
        Suite::Fast | Suite::Visual | Suite::Performance => {}
    }
    let status = command
        .current_dir(root())
        .status()
        .map_err(|e| format!("Failed to execute {name}: {e}"))?;
    if !status.success() {
        return Err(format!("{suite:?} failed with {status}"));
    }
    let elapsed = start.elapsed();
    eprintln!("{suite:?} completed in {elapsed:?}");
    if matches!(suite, Suite::Visual | Suite::Performance) {
        Ok(())
    } else {
        budget("Fast tests", elapsed, Duration::from_secs(5))
    }
}
