use std::sync::atomic::{AtomicI32, Ordering};

/// Whether to create a render scheduler when the mixer device is created.
pub static USE_RENDER_SCHEDULER: AtomicI32 = AtomicI32::new(1);
/// Whether to pre-allocate per-source scratch buffers up front.
pub static PRE_ALLOCATE_SOURCE_BUFFERS: AtomicI32 = AtomicI32::new(0);

/// Return whether the audio render scheduler is enabled.
pub fn use_render_scheduler() -> bool {
    USE_RENDER_SCHEDULER.load(Ordering::Relaxed) != 0
}

/// Configure whether the audio render scheduler is enabled.
pub fn set_use_render_scheduler(enabled: bool) {
    USE_RENDER_SCHEDULER.store(i32::from(enabled), Ordering::Relaxed);
}

/// Return whether source buffers are pre-allocated.
pub fn pre_allocate_source_buffers() -> bool {
    PRE_ALLOCATE_SOURCE_BUFFERS.load(Ordering::Relaxed) != 0
}

/// Configure whether source buffers are pre-allocated.
pub fn set_pre_allocate_source_buffers(enabled: bool) {
    PRE_ALLOCATE_SOURCE_BUFFERS.store(i32::from(enabled), Ordering::Relaxed);
}
