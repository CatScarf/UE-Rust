use render_core::vertex::FVertexFactory;

pub struct FRHIFrame<'a> {
    pub width: u32,
    pub height: u32,
    pub screen_probes: bool,
    pub primary_view: Option<[u32; 6]>,
    pub scene: &'a [u8],
    pub slate: &'a [u8],
    pub vertices: FVertexFactory,
    pub capture: bool,
}

pub trait FDynamicRHI {
    /// Render the current scene and return a tightly packed BGRA capture on request.
    fn draw(&mut self, frame: FRHIFrame<'_>) -> Result<Option<Vec<u8>>, String>;
}
