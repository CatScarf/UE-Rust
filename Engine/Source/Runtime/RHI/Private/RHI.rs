use render_core::vertex::FVertexFactory;

#[path = "RHIResources.rs"]
mod resources;
pub use resources::{FRHICopyTextureInfo, FRHITextureDesc, FUpdateTextureRegion2D};

pub struct FRHIView {
    pub scissor: [i32; 4],
    pub scene_offset: usize,
}

pub struct FRHIFrame<'a> {
    pub width: u32,
    pub height: u32,
    pub screen_probes: bool,
    pub primary_view: Option<[u32; 6]>,
    pub additional_views: &'a [FRHIView],
    pub scene: &'a [u8],
    pub slate: &'a [u8],
    pub vertices: FVertexFactory,
    pub capture: bool,
}

#[derive(Debug, Copy, Clone)]
pub struct FGPUTimings {
    pub scene_upload_bytes: usize,
    pub slate_upload_bytes: usize,
    pub upload: std::time::Duration,
    pub gather: std::time::Duration,
    pub filter: std::time::Duration,
    pub primary: std::time::Duration,
    pub composite: std::time::Duration,
    pub readback: std::time::Duration,
}

pub trait FDynamicRHI {
    /// Enable timestamp queries on frames without a screenshot.
    fn set_gpu_timing(&mut self, enabled: bool);

    /// Return queue timings for the most recent profiled frame.
    fn gpu_timings(&self) -> Option<FGPUTimings>;

    /// Render the current scene and return a tightly packed BGRA capture on request.
    fn draw(&mut self, frame: FRHIFrame<'_>) -> Result<Option<Vec<u8>>, String>;
}
