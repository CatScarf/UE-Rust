use render_core::{FShaderParameters, vertex::FVertexFactory};
use rhi::{FDynamicRHI, FRHIFrame};
use ue_engine::{FSceneView, UWorld};

pub struct FSceneRenderer {
    pub backend: Box<dyn FDynamicRHI>,
}
impl FSceneRenderer {
    /// Pack camera vectors and visible primitives into the shader's row layout.
    fn parameters(view: &FSceneView, world: &UWorld, width: u32) -> FShaderParameters {
        let mut data = FShaderParameters::default();
        data.push(view.origin, view.focal);
        data.push(view.right, view.center[0]);
        data.push(view.up, view.center[1]);
        data.push(view.forward, f32::from(view.lit));
        data.push(
            [
                world.actors.iter().filter(|a| a.visible).count() as f32,
                f32::from(view.grid),
                width as f32,
            ],
            0.,
        );
        for (i, actor) in world.actors.iter().enumerate().filter(|(_, a)| a.visible) {
            data.push(actor.location, f32::from(view.selected == Some(i)));
            data.push(
                actor.size.map(|v| v * 0.5),
                f32::from(actor.label.starts_with("Floor")),
            );
        }
        data
    }

    /// Bind the scene, UI layer and fullscreen vertex factory for presentation.
    pub fn render(
        &mut self,
        view: &FSceneView,
        world: &UWorld,
        size: (u32, u32),
        slate: &[u8],
        capture: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        let (width, height) = size;
        let params = Self::parameters(view, world, width);
        self.backend
            .draw(FRHIFrame {
                width,
                height,
                scene: params.bytes(),
                slate,
                vertices: FVertexFactory::fullscreen(),
                capture,
            })
            .map_err(|e| format!("Scene pass failed: {e}"))
    }
}
