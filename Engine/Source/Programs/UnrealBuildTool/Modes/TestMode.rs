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
    let name = if suite == Suite::Visual {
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
    if suite == Suite::Visual {
        shader_format_d3d::compile(&root())
            .map_err(|e| format!("Visual shader build failed: {e}"))?;
        args.extend(["--features", "visual"]);
    }
    let messages = build::messages(&args).map_err(|e| format!("Failed to compile tests: {e}"))?;
    let start = Instant::now();
    let path = messages
        .iter()
        .find(|m| m["target"]["name"] == name && m["executable"].is_string())
        .and_then(|m| m["executable"].as_str())
        .ok_or_else(|| format!("Missing {name} harness"))?;
    let mut command = Command::new(path);
    match suite {
        Suite::Unit => {
            command.arg("--unit");
        }
        Suite::Integration => {
            command.arg("--integration");
        }
        Suite::Fast | Suite::Visual => {}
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
    if suite == Suite::Visual {
        Ok(())
    } else {
        budget("Fast tests", elapsed, Duration::from_secs(5))
    }
}
