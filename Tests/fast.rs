#[path = "integration/main.rs"]
mod integration;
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
        None => {
            unit::run().map_err(|e| format!("Unit suite failed: {e}"))?;
            integration::run().map_err(|e| format!("Integration suite failed: {e}"))
        }
        Some("--unit") => unit::run().map_err(|e| format!("Unit suite failed: {e}")),
        Some("--integration") => {
            integration::run().map_err(|e| format!("Integration suite failed: {e}"))
        }
        Some(other) => Err(format!("Invalid suite {other}")),
    }
}
