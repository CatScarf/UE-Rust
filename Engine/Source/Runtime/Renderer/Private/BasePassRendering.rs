use super::{FSceneView, UWorld, hit_proxy_rendering::FHitProxyMesh};
use ue_engine::{EViewModeIndex, scene_component::EComponentMobility};

/// Convert static mesh proxy colors and selection intensity into display-space vertex colors.
fn wire_color(mobility: EComponentMobility, selected: bool) -> [u8; 4] {
    let linear = if selected {
        [0.84_f32, 0.92, 0.02]
    } else {
        let color = match mobility {
            EComponentMobility::Static => [0u8, 255, 255],
            EComponentMobility::Stationary => [128, 128, 255],
            EComponentMobility::Movable => [255, 0, 255],
        };
        color.map(|c| {
            let value = f32::from(c) / 255.;
            let linear = if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            };
            linear * 0.5_f32.powf(2.2)
        })
    };
    let [r, g, b] = linear.map(|v| {
        let srgb = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        };
        (srgb * 255.).round() as u8
    });
    [r, g, b, 255]
}

/// Build one camera-independent indexed stream per visible wireframe pane.
fn collect(view: &FSceneView, world: &UWorld) -> Result<FHitProxyMesh, String> {
    let mut mesh = FHitProxyMesh::default();
    for (i, actor) in world.actors.iter().enumerate() {
        if !actor.visible || view.hidden(world, i) {
            continue;
        }
        let bounds;
        let (faces, mobility) = if let Some(scene) = &world.geometry {
            let Some(Some(shape)) = scene.components.get(i) else {
                continue;
            };
            let mobility = shape
                .root
                .as_ref()
                .map_or(EComponentMobility::Static, |root| root.mobility);
            (
                shape
                    .position_buffer()
                    .map_err(|e| format!("Index wireframe {i}: {e}"))?,
                mobility,
            )
        } else {
            bounds = ue_engine::mesh::FPositionVertexBuffer::from_triangles(
                &FHitProxyMesh::box_faces(actor.location, actor.size),
            )
            .map_err(|e| format!("Index wire box {i}: {e}"))?;
            (&bounds, EComponentMobility::Static)
        };
        let color = wire_color(mobility, view.is_selected(i));
        mesh.append(faces, [0.; 3], i, color)
            .map_err(|e| format!("Wireframe primitive {i}: {e}"))?;
    }
    Ok(mesh)
}

/// Move camera translation into the matrix so camera motion does not invalidate vertex buffers.
pub(super) fn wireframes(
    views: &[FSceneView],
    world: &UWorld,
) -> Result<Vec<rhi::FRHIWireframe>, String> {
    let mut result = Vec::new();
    for (view_index, view) in views.iter().enumerate() {
        let r = view.rect;
        if view.mode != EViewModeIndex::BrushWireframe || r.width() <= 0 || r.height() <= 0 {
            continue;
        }
        if r.min.x < 0 || r.min.y < 0 {
            return Err(format!("Negative wireframe origin {r:?}"));
        }
        let mesh = collect(view, world).map_err(|e| format!("Collect pane {view_index}: {e}"))?;
        let mut transform = FHitProxyMesh::projection(view, [r.min.x, r.min.y, r.max.x, r.max.y]);
        let [x, y, z] = view.origin;
        let [a, b, c, d] = transform;
        transform[3] = std::array::from_fn(|i| d[i] - x * a[i] - y * b[i] - z * c[i]);
        result.push(rhi::FRHIWireframe {
            view_index,
            rect: [
                r.min.x as u32,
                r.min.y as u32,
                r.width() as u32,
                r.height() as u32,
            ],
            transform,
            vertices: mesh.vertices,
            indices: mesh.indices,
        });
    }
    Ok(result)
}
