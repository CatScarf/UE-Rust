use std::sync::atomic::{AtomicBool, Ordering};

static SHOULD_RAISE_CLOCK_HANDLE_SCRIPT_ERRORS: AtomicBool = AtomicBool::new(true);

/// Return whether unreachable clocks should raise script errors instead of logging.
pub fn should_raise_clock_handle_script_errors() -> bool {
    SHOULD_RAISE_CLOCK_HANDLE_SCRIPT_ERRORS.load(Ordering::Relaxed)
}

/// Configure the unreachable-clock script-error behavior.
pub fn set_should_raise_clock_handle_script_errors(value: bool) {
    SHOULD_RAISE_CLOCK_HANDLE_SCRIPT_ERRORS.store(value, Ordering::Relaxed);
}
