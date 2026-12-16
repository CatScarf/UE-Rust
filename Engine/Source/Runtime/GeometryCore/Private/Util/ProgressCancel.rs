use std::sync::atomic::{AtomicBool, Ordering};

/// Thread-safe cooperative cancellation and nested progress tracker matching UE 6 FProgressCancel.
#[derive(Debug, Default)]
pub struct FProgressCancel {
    cancelled: AtomicBool,
    progress_fraction: f32,
}

impl FProgressCancel {
    /// Construct a fresh uncancelled progress tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Signal cancellation across threads.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Return true when cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Record normalized `[0, 1]` progress fraction.
    pub fn set_progress(&mut self, fraction: f32) {
        self.progress_fraction = fraction.clamp(0.0, 1.0);
    }

    /// Return the current normalized progress fraction.
    pub fn progress(&self) -> f32 {
        self.progress_fraction
    }
}
