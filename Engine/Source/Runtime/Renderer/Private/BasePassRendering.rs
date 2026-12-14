#[path = "ConvexVolume.rs"]
mod volume;
use super::{FSceneView, UWorld, hit_proxy_rendering::FHitProxyMesh};
use ue_engine::{EViewModeIndex, scene_component::EComponentMobility};
use volume::FConvexVolume;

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
pub(super) fn collect(view: &FSceneView, world: &UWorld) -> Result<FHitProxyMesh, String> {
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

/// Resolve geometric normals for static meshes without imported corner normal attributes.
fn geometric_normal([a, b, c]: ue_engine::mesh::Triangle) -> Option<[f32; 3]> {
    let ab: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let ac: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
    let cross: [f32; 3] = std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        ab[j] * ac[k] - ab[k] * ac[j]
    });
    let length = cross.iter().map(|n| n * n).sum::<f32>().sqrt();
    (length > 1e-12 && length.is_finite()).then(|| cross.map(|v| v / length))
}

/// Bind opaque sections only when every visible material can run in the hardware pass.
pub(super) fn opaque(
    view: &FSceneView,
    world: &UWorld,
    clock: [f32; 2],
    processor: &mut super::mesh_pass::FMeshPassProcessor,
    culled: &mut usize,
) -> Result<Option<rhi::FRHIBasePass>, String> {
    use super::mesh_pass::FMeshMaterialShader;

    let mut sections = Vec::new();
    use rhi::EGBufferChannel as Channel;
    use ue_engine::ESceneTextureId as Source;
    let r = view.rect;
    if view.mode != EViewModeIndex::VisualizeBuffer
        || view.parallel
        || view.mesh_edges
        || view.material_preview.is_some()
        || view.preview_program.is_some()
        || view.selected.is_some()
        || !view.additional_selected.is_empty()
        || r.width() <= 0
        || r.height() <= 0
        || r.min.x < 0
        || r.min.y < 0
    {
        return Ok(None);
    }
    let Some(scene) = &world.geometry else {
        return Ok(None);
    };
    let channel = match view.buffer {
        Source::BaseColor => Channel::BaseColor,
        Source::MaterialAO => Channel::MaterialAO,
        Source::WorldNormal => Channel::WorldNormal,
        Source::Metallic => Channel::Metallic,
        Source::Specular => Channel::Specular,
        Source::Roughness => Channel::Roughness,
    };
    let transform = FHitProxyMesh::projection(view, [r.min.x, r.min.y, r.max.x, r.max.y]);
    let volume = FConvexVolume::from_projection(transform, view.origin);
    let mut vertices = Vec::new();
    for (i, actor) in world.actors.iter().enumerate() {
        if !actor.visible || view.hidden(world, i) {
            continue;
        }
        let Some(Some(shape)) = scene.components.get(i) else {
            return Ok(None);
        };
        let (center, size) = shape.render_bounds();
        if !volume.intersects(center, size) {
            *culled += 1;
            continue;
        }
        for batch in shape.batches(view.surface_override.is_some()) {
            let mut material = if let Some(inputs) = view.surface_override {
                FMeshMaterialShader::uniform(inputs)
            } else {
                let Some(resource) = batch.resource() else {
                    return Ok(None);
                };
                if let Some(program) = &resource.program {
                    use ue_engine::material_compiler::EBlendMode;
                    if matches!(
                        program.blend,
                        EBlendMode::Additive | EBlendMode::Translucent
                    ) {
                        continue;
                    }
                    let Some(shader) = processor
                        .material(program, channel)
                        .map_err(|e| format!("Primitive {i} material: {e}"))?
                    else {
                        return Ok(None);
                    };
                    shader
                } else {
                    FMeshMaterialShader::uniform(resource.inputs)
                }
            };
            let tangent_space = material
                .pixel_shader
                .as_ref()
                .is_some_and(|code| code.tangent_space);
            let inputs = material.inputs;
            let start = vertices.len();
            let properties = [
                inputs.metallic,
                inputs.specular,
                inputs.roughness,
                1. / 255.,
            ];
            vertices
                .try_reserve(batch.triangles().len() * 3)
                .map_err(|e| format!("Reserve GBuffer primitive {i}: {e}"))?;
            for triangle in batch.triangles() {
                let face = shape.render_faces()[triangle];
                let Some(flat) = geometric_normal(face) else {
                    continue;
                };
                let tangent = if tangent_space {
                    let Some(frame) = shape.tangent_frame(triangle) else {
                        return Ok(None);
                    };
                    Some(frame)
                } else {
                    None
                };
                let normals = shape.normals().get(triangle).copied().unwrap_or([flat; 3]);
                let normals = normals.map(|normal| if normal == [0.; 3] { flat } else { normal });
                // Varying normals need the material shader's per-pixel normalization after interpolation.
                if material.pixel_shader.is_none()
                    && matches!(channel, Channel::WorldNormal)
                    && (normals[0] != normals[1] || normals[1] != normals[2])
                {
                    let Some(shader) = processor
                        .smooth_normals()
                        .map_err(|e| format!("Primitive {i} normals: {e}"))?
                    else {
                        return Ok(None);
                    };
                    material.pixel_shader = Some(shader);
                }
                for (corner, (position, normal)) in face.into_iter().zip(normals).enumerate() {
                    let Some(coordinates) = material.coordinates(
                        shape
                            .texture_coordinates()
                            .get(triangle)
                            .map(|face| face[corner]),
                    ) else {
                        return Ok(None);
                    };
                    vertices.push(rhi::FGBufferVertex {
                        coordinates,
                        position: std::array::from_fn(|axis| position[axis] - view.origin[axis]),
                        normal,
                        // A translated normal pass does not consume uniform surface properties.
                        properties: tangent.map_or(properties, |basis| basis[corner]),
                        base_color: inputs.base_color,
                    });
                }
            }
            if start < vertices.len() {
                sections.push(rhi::FRHIGBufferSection {
                    first: u32::try_from(start).map_err(|e| format!("Primitive {i} start: {e}"))?,
                    count: u32::try_from(vertices.len() - start)
                        .map_err(|e| format!("Primitive {i} size: {e}"))?,
                    textures: material.textures,
                    pixel_shader: material.pixel_shader,
                });
            }
        }
    }
    if vertices.is_empty() {
        return Ok(None);
    }
    if !view.focal.is_finite() || view.focal <= 0. {
        return Err("Invalid perspective focal length".into());
    }
    let cx = view.center[0] - r.min.x as f32;
    let cy = view.center[1] - r.min.y as f32;
    let mut inverse = [[0.; 4]; 4];
    for axis in 0..3 {
        let dx = view.right[axis] / view.focal;
        let dy = -view.up[axis] / view.focal;
        inverse[0][axis] = dx;
        inverse[1][axis] = dy;
        inverse[3][axis] = view.forward[axis] - cx * dx - cy * dy;
    }
    inverse[2][3] = transform[3][2].recip();
    Ok(Some(rhi::FRHIBasePass {
        sv_position_to_translated_world: inverse,
        clock,
        origin: view.origin,
        forward: view.forward,
        sections,
        rect: [
            r.min.x as u32,
            r.min.y as u32,
            r.width() as u32,
            r.height() as u32,
        ],
        transform,
        vertices: std::sync::Arc::new(vertices),
        channel,
    }))
}
