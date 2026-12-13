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

/// Compile tests before measuring the independent processes.
pub fn run(suite: Suite) -> Outcome<()> {
    let names: &[&str] = match suite {
        Suite::Fast => &["unit", "integration"],
        Suite::Unit => &["unit"],
        Suite::Integration => &["integration"],
        Suite::Visual => &["visual"],
    };
    let mut args = vec![
        "test",
        "-p",
        "ue-tests",
        "--no-run",
        "--message-format=json-render-diagnostics",
    ];
    if suite == Suite::Visual {
        args.extend(["--features", "visual"]);
    }
    for name in names {
        args.extend(["--test", name]);
    }
    let messages = build::messages(&args).map_err(|e| format!("Failed to compile tests: {e}"))?;
    let start = Instant::now();
    for &name in names {
        let path = messages
            .iter()
            .find(|m| m["target"]["name"] == name && m["executable"].is_string())
            .and_then(|m| m["executable"].as_str())
            .ok_or_else(|| format!("Missing {name} harness"))?;
        let status = Command::new(path)
            .current_dir(root())
            .status()
            .map_err(|e| format!("Failed to execute {name}: {e}"))?;
        if !status.success() {
            return Err(format!("{name} failed with {status}"));
        }
    }
    let elapsed = start.elapsed();
    eprintln!("{suite:?} completed in {elapsed:?}");
    if suite == Suite::Visual {
        Ok(())
    } else {
        budget("Fast tests", elapsed, Duration::from_secs(5))
    }
}
