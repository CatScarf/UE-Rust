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
        data.push(
            view.origin,
            if view.parallel {
                -view.focal
            } else {
                view.focal
            },
        );
        data.push(view.right, view.center[0]);
        data.push(view.up, view.center[1]);
        data.push(view.forward, view.mode as i32 as f32);
        let visible = world.actors.iter().enumerate().filter(|(_, a)| a.visible);
        let count = visible.clone().count();
        let preview = view.material_preview;
        let lights = world
            .partition
            .as_ref()
            .map_or(&[][..], |p| p.lights.as_slice());
        let mut offset = 6 + count * 5 + usize::from(preview.is_some()) * 3 + 2 * lights.len();
        data.push(
            [count as f32, f32::from(view.grid), width as f32],
            f32::from(world.geometry.is_some()) + 2. * f32::from(preview.is_some()),
        );
        if let Some(p) = preview {
            let r = p.rect;
            data.push(
                [
                    (r.min.x + r.max.x) as f32 * 0.5,
                    (r.min.y + r.max.y) as f32 * 0.5,
                    r.width() as f32 * 0.5,
                ],
                r.height() as f32 * 0.5,
            );
            data.push(p.inputs.base_color, p.inputs.roughness);
            data.push(p.light.map(|v| v * p.exposure), p.inputs.metallic);
        }
        data.push([lights.len() as f32, 0., 0.], 0.);
        for light in lights {
            data.push(light.direction, f32::from(light.cast_shadows));
            data.push(light.irradiance(), 0.);
        }
        for (i, actor) in visible.clone() {
            data.push(actor.location, f32::from(view.selected == Some(i)));
            data.push(
                actor.size.map(|v| v * 0.5),
                f32::from(actor.label.starts_with("Floor")),
            );
            let (n, stride, nodes) = if let Some(scene) = &world.geometry {
                let c = scene
                    .components
                    .get(i)
                    .and_then(Option::as_ref)
                    .ok_or_else(|| format!("Missing geometry for row {i}"))?;
                if !c.uv0.is_empty() && c.uv0.len() != c.faces.len() {
                    return Err(format!("UV count mismatch on row {i}"));
                }
                (
                    c.faces.len(),
                    if c.uv0.is_empty() { 3 } else { 5 },
                    c.tree.nodes.len(),
                )
            } else {
                (0, 3, 0)
            };
            let rows = n * stride + nodes * 2;
            if offset + rows > 16_777_216 {
                return Err("Scene exceeds exact shader address range".into());
            }
            data.push(
                [offset as f32, rows as f32, stride as f32],
                f32::from(view.mesh_edges),
            );
            let surface = view.surface_override.or_else(|| {
                world
                    .geometry
                    .as_ref()
                    .and_then(|s| s.components[i].as_ref())
                    .and_then(|c| c.surface.as_ref())
                    .and_then(|r| r.as_ref().ok())
                    .copied()
            });
            if let Some(m) = surface {
                data.push(m.base_color, m.roughness);
                data.push([m.metallic, 0., 0.], 1.);
            } else {
                data.push([0.; 3], 0.);
                data.push([0.; 3], 0.);
            }
            offset += rows;
        }
        if let Some(scene) = &world.geometry {
            for (i, _) in visible {
                let component = scene.components[i]
                    .as_ref()
                    .ok_or("Missing mesh component")?;
                let stride = if component.uv0.is_empty() { 3 } else { 5 };
                for node in &component.tree.nodes {
                    let pad: [f32; 3] = std::array::from_fn(|i| {
                        0.001 + node.min[i].abs().max(node.max[i].abs()) * f32::EPSILON * 4.
                    });
                    data.push(
                        std::array::from_fn(|i| node.min[i] - pad[i]),
                        (node.skip * 2 + node.end * stride) as f32,
                    );
                    data.push(
                        std::array::from_fn(|i| node.max[i] + pad[i]),
                        node.count as f32,
                    );
                    for &face in &component.tree.triangles[node.end - node.count..node.end] {
                        let [a, b, c] = component.faces[face];
                        data.push(a, 0.);
                        data.push(std::array::from_fn(|axis| b[axis] - a[axis]), 0.);
                        data.push(std::array::from_fn(|axis| c[axis] - a[axis]), 0.);
                        if let Some([p, q, r]) = component.uv0.get(face) {
                            data.push([p[0], p[1], q[0]], q[1]);
                            data.push([r[0], r[1], 0.], 0.);
                        }
                    }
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
