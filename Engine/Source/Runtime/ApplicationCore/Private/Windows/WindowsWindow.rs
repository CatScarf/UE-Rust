use std::sync::Arc;
pub use winit;
use winit::{dpi::PhysicalSize, event_loop::ActiveEventLoop, window::Window};

/// Create a resizable native window with a physical pixel client area.
pub fn create(
    events: &ActiveEventLoop,
    title: &str,
    size: PhysicalSize<u32>,
) -> Result<Arc<Window>, String> {
    let attributes = Window::default_attributes()
        .with_title(title)
        .with_decorations(false)
        .with_inner_size(size)
        .with_min_inner_size(PhysicalSize::new(960, 600));
    events
        .create_window(attributes)
        .map(Arc::new)
        .map_err(|e| format!("Failed to create {title} window: {e}"))
}
