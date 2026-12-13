use std::{env, process::ExitCode};

/// Report the complete error chain to the invoking terminal.
fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let result = ubt::Mode::parse(&args).and_then(|mode| {
        mode.run()
            .map_err(|e| format!("Failed to run {}: {e}", args.join(" ")))
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ubt: {error}");
            ExitCode::FAILURE
        }
    }
}
