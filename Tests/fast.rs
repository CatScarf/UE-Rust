#[path = "unit/geometry_core.rs"]
mod geometry_core;
#[path = "integration/main.rs"]
mod integration;
#[path = "unit/movie_scene_runtime.rs"]
mod movie_scene_runtime;
mod sky;
#[path = "unit/main.rs"]
mod unit;
#[path = "integration/VVMAssembler.rs"]
pub mod vvm_assembler;
#[path = "integration/VVMTestValues.rs"]
pub mod vvm_test_values;

/// Run both independent suites with one process startup unless a single suite was requested.
fn main() -> Result<(), String> {
    let mode = std::env::args().nth(1);
    match mode.as_deref() {
        None => std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .name("fast-unit".into())
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, unit::run)
                .map_err(|e| format!("Launch unit suite: {e}"))?;
            geometry_core::run().map_err(|e| format!("GeometryCore suite failed: {e}"))?;
            movie_scene_runtime::run().map_err(|e| format!("MovieScene suite failed: {e}"))?;
            let integration = integration::run();
            match worker.join() {
                Ok(result) => result.map_err(|e| format!("Unit suite failed: {e}"))?,
                Err(payload) => std::panic::resume_unwind(payload),
            }
            integration.map_err(|e| format!("Integration suite failed: {e}"))
        }),
        Some("--unit") => unit::run().map_err(|e| format!("Unit suite failed: {e}")),
        Some("--integration") => {
            integration::run().map_err(|e| format!("Integration suite failed: {e}"))
        }
        Some(other) => Err(format!("Invalid suite {other}")),
    }
}
