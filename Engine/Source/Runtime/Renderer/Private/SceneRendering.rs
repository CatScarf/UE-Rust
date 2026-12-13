use render_core::{FShaderParameters, vertex::FVertexFactory};
use rhi::{FDynamicRHI, FRHIFrame};
use ue_engine::{FSceneView, UWorld};

pub struct FSceneRenderer {
    pub backend: Box<dyn FDynamicRHI>,
}
impl FSceneRenderer {
    /// Pack camera vectors and visible primitives into the shader's row layout.
    fn parameters(
        view: &FSceneView,
        world: &UWorld,
        width: u32,
    ) -> Result<FShaderParameters, String> {
        let mut data = FShaderParameters::default();
        data.push(view.origin, view.focal);
        data.push(view.right, view.center[0]);
        data.push(view.up, view.center[1]);
        data.push(view.forward, f32::from(view.lit));
        let visible = world.actors.iter().enumerate().filter(|(_, a)| a.visible);
        let count = visible.clone().count();
        let mut offset = 5 + count * 3;
        data.push(
            [count as f32, f32::from(view.grid), width as f32],
            f32::from(world.collision.is_some()),
        );
        for (i, actor) in visible.clone() {
            data.push(actor.location, f32::from(view.selected == Some(i)));
            data.push(
                actor.size.map(|v| v * 0.5),
                f32::from(actor.label.starts_with("Floor")),
            );
            let n = if let Some(scene) = &world.collision {
                scene
                    .components
                    .get(i)
                    .and_then(Option::as_ref)
                    .ok_or_else(|| format!("Missing geometry for row {i}"))?
                    .faces
                    .len()
            } else {
                0
            };
            if offset + n * 3 > 16_777_216 {
                return Err("Scene exceeds exact shader address range".into());
            }
            data.push([offset as f32, n as f32, 0.], 0.);
            offset += 3 * n;
        }
        if let Some(scene) = &world.collision {
            for (i, _) in visible {
                let component = scene.components[i]
                    .as_ref()
                    .ok_or("Missing collision component")?;
                for &[a, b, c] in &component.faces {
                    data.push(a, 0.);
                    data.push(std::array::from_fn(|axis| b[axis] - a[axis]), 0.);
                    data.push(std::array::from_fn(|axis| c[axis] - a[axis]), 0.);
                }
            }
        }
        Ok(data)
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
        let params = Self::parameters(view, world, width)
            .map_err(|e| format!("Scene upload preparation failed: {e}"))?;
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
