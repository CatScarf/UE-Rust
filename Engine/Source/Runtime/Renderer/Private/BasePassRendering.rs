#[path = "MeshDrawCommands.rs"]
mod mesh_draw_commands;
#[path = "ParticleRendering.rs"]
mod particles;
#[path = "ShadowSetup.rs"]
mod shadow_setup;
#[path = "ConvexVolume.rs"]
pub(super) mod volume;
use super::{FSceneView, UWorld, hit_proxy_rendering::FHitProxyMesh};
use ue_engine::{EViewModeIndex, scene_component::EComponentMobility};
use volume::FConvexVolume;

#[derive(PartialEq)]
struct FDrawKey {
    mesh: u64,
    revision: u64,
    vertex_clock: Option<[u32; 2]>,
    primitive: u32,
    inputs: [u32; 6],
    extra_uv: [u8; 7],
    vertex_color: bool,
    two_sided: bool,
    tangent: bool,
    uv: bool,
    triangles: usize,
}

pub(super) struct FDeferredStream {
    keys: Vec<FDrawKey>,
    ranges: Vec<mesh_draw_commands::FMeshDrawCommand>,
    origin: [f32; 3],
    geometry: std::sync::Arc<rhi::FRHIIndexedGeometry>,
    card_fallback_triangles: usize,
}

impl FDeferredStream {
    /// Look up an ordered subset when primitives migrate from the resident buffer to transient draws.
    fn retained_draws(&self, keys: &[FDrawKey], indices: &mut Vec<usize>) -> bool {
        if keys.len() == self.keys.len() {
            return keys == self.keys;
        }
        if keys.len() > self.keys.len() || keys.is_empty() {
            return false;
        }
        let mut cursor = 0;
        indices.reserve(keys.len());
        for key in keys {
            while self
                .keys
                .get(cursor)
                .is_some_and(|old| old.primitive < key.primitive)
            {
                cursor += 1
            }
            if self.keys.get(cursor) != Some(key) {
                return false;
            }
            indices.push(cursor);
            cursor += 1;
        }
        true
    }

    /// Preserve vertex data across camera movement while rebasing its original translated origin.
    fn rebase(&self, view: &FSceneView, matrix: &mut [[f32; 4]; 4]) {
        let [a, b, c, d] = *matrix;
        let [x, y, z] = std::array::from_fn(|i| self.origin[i] - view.origin[i]);
        matrix[3] = std::array::from_fn(|i| d[i] + x * a[i] + y * b[i] + z * c[i]);
    }
}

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
    collect_primitives(view, world, |_| true).map_err(|e| format!("Collect wireframe: {e}"))
}

/// Index the requested subset without rebuilding positions for unrelated scene primitives.
pub(super) fn collect_primitives(
    view: &FSceneView,
    world: &UWorld,
    include: impl Fn(usize) -> bool,
) -> Result<FHitProxyMesh, String> {
    let mut mesh = FHitProxyMesh::default();
    for (i, actor) in world.actors.iter().enumerate() {
        if !include(i) || !actor.visible || view.hidden(world, i) {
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
    for proxy in view.camera_proxies(world).filter(|p| include(p.owner)) {
        let color = wire_color(EComponentMobility::Movable, view.is_selected(proxy.owner));
        let positions = proxy
            .mesh
            .position_buffer()
            .map_err(|e| format!("Camera wireframe: {e}"))?;
        mesh.append(positions, [0.; 3], proxy.owner, color)
            .map_err(|e| format!("Camera hit proxy: {e}"))?;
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

/// Reconstruct a signed texture basis for sections merged without imported tangents.
fn triangle_basis(
    face: ue_engine::mesh::Triangle,
    uv: Option<[[f32; 2]; 3]>,
    normals: [[f32; 3]; 3],
) -> [[f32; 4]; 3] {
    let [a, b, c] = face;
    let ab: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let ac: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
    let [u, v, w] = uv.unwrap_or_default();
    let det = (v[0] - u[0]) * (w[1] - u[1]) - (w[0] - u[0]) * (v[1] - u[1]);
    let axis: [f32; 3] =
        std::array::from_fn(|i| ((w[1] - u[1]) * ab[i] - (v[1] - u[1]) * ac[i]) * det.signum());
    let other: [f32; 3] =
        std::array::from_fn(|i| ((v[0] - u[0]) * ac[i] - (w[0] - u[0]) * ab[i]) * det.signum());
    normals.map(|n| {
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let scale = dot(axis, n) / dot(n, n);
        let mut t = std::array::from_fn(|i| axis[i] - scale * n[i]);
        if dot(t, t) < 1e-12 || det.abs() < 1e-12 {
            t = if n[0].abs() > n[2].abs() {
                [-n[1], n[0], 0.]
            } else {
                [0., -n[2], n[1]]
            };
        }
        let length = dot(t, t).sqrt();
        let [x, y, z] = t.map(|e| e / length);
        let cross = [
            n[1] * z - n[2] * y,
            n[2] * x - n[0] * z,
            n[0] * y - n[1] * x,
        ];
        [x, y, z, if dot(cross, other) < 0. { -1. } else { 1. }]
    })
}

/// Extract affine matrix rows in forward (local-to-world) or inverse (world-to-local) form.
fn affine_rows(t: ue_core::transform::FTransform, inverse: bool) -> [[f32; 4]; 3] {
    let origin = if inverse {
        t.inverse_position([0.; 3])
    } else {
        t.position([0.; 3])
    };
    let cols = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| {
        if inverse {
            t.inverse_position(a)
        } else {
            t.position(a)
        }
    });
    std::array::from_fn(|row| {
        [
            (cols[0][row] - origin[row]) as f32,
            (cols[1][row] - origin[row]) as f32,
            (cols[2][row] - origin[row]) as f32,
            origin[row] as f32,
        ]
    })
}

/// Populate tail MaterialUniforms slots in exact FHLSLMaterialTranslator allocation order.
fn push_tail_uniforms(
    shader: &mut Option<std::sync::Arc<rhi::FRHIMaterialShader>>,
    batch: ue_engine::mesh::FStaticMeshBatch<'_>,
    world_to_clip: [[f32; 4]; 4],
    view_size_inv: [f32; 4],
) {
    let Some(shader) = shader.as_mut() else {
        return;
    };
    if !(shader.object_bounds
        || shader.world_to_clip
        || shader.view_size
        || shader.world_to_local
        || shader.local_to_world)
    {
        return;
    }
    let shader = std::sync::Arc::make_mut(shader);
    if shader.object_bounds {
        let (center, _) = batch.mesh.render_bounds();
        let [x, y, z] = center;
        let radius = batch
            .mesh
            .render_faces()
            .iter()
            .flatten()
            .map(|p| (p[0] - x).powi(2) + (p[1] - y).powi(2) + (p[2] - z).powi(2))
            .fold(0f32, f32::max)
            .sqrt();
        shader.uniforms.push([x, y, z, radius]);
    }
    if shader.world_to_clip {
        shader.uniforms.extend(world_to_clip);
    }
    if shader.view_size {
        shader.uniforms.push(view_size_inv);
    }
    if shader.world_to_local {
        shader
            .uniforms
            .extend(affine_rows(batch.world_transform(), true));
    }
    if shader.local_to_world {
        shader
            .uniforms
            .extend(affine_rows(batch.world_transform(), false));
    }
}

/// Compute view transform and inverse size shared by base-pass and post-process materials.
fn view_projection_and_size(
    view: &FSceneView,
    clip_rect: [i32; 4],
    extent: [u32; 2],
) -> ([[f32; 4]; 4], [[f32; 4]; 4], [f32; 4]) {
    let transform = FHitProxyMesh::projection(view, clip_rect);
    let mut world_to_clip = transform;
    let [wa, wb, wc, wd] = world_to_clip;
    world_to_clip[3] = std::array::from_fn(|k| {
        wd[k] - view.origin[0] * wa[k] - view.origin[1] * wb[k] - view.origin[2] * wc[k]
    });
    let [w, h] = [extent[0].max(1) as f32, extent[1].max(1) as f32];
    (transform, world_to_clip, [w, h, w.recip(), h.recip()])
}

/// Populate tail MaterialUniforms slots for full-screen MD_PostProcess material draws.
pub(super) fn push_post_process_tail_uniforms(
    shader: &mut std::sync::Arc<rhi::FRHIMaterialShader>,
    view: &FSceneView,
    extent: [u32; 2],
) {
    if !(shader.object_bounds
        || shader.world_to_clip
        || shader.view_size
        || shader.world_to_local
        || shader.local_to_world)
    {
        return;
    }
    let (_, world_to_clip, view_size_inv) =
        view_projection_and_size(view, [0, 0, extent[0] as i32, extent[1] as i32], extent);
    let inner = std::sync::Arc::make_mut(shader);
    if inner.object_bounds {
        inner.uniforms.push([0.; 4]);
    }
    if inner.world_to_clip {
        inner.uniforms.extend(world_to_clip);
    }
    if inner.view_size {
        inner.uniforms.push(view_size_inv);
    }
    let identity = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];
    if inner.world_to_local {
        inner.uniforms.extend(identity);
    }
    if inner.local_to_world {
        inner.uniforms.extend(identity);
    }
}

/// Bind opaque sections only when every visible material can run in the hardware pass.
pub(super) fn opaque(
    view: &FSceneView,
    world: &UWorld,
    clock: [f32; 2],
    processor: &mut super::mesh_pass::FMeshPassProcessor,
    timings: &mut super::FRenderTimings,
    primary: bool,
    lights: &[crate::light_rendering::FLocalLightSceneProxy],
) -> Result<Option<rhi::FRHIBasePass>, String> {
    use super::mesh_pass::FMeshMaterialShader;

    let mut sections = Vec::new();
    use rhi::EGBufferChannel as Channel;
    use ue_engine::ESceneTextureId as Source;
    let r = view.rect;
    let deferred = primary
        && matches!(
            view.mode,
            EViewModeIndex::Lit | EViewModeIndex::LightingOnly
        )
        && world.partition.is_some();
    if (!deferred && view.mode != EViewModeIndex::VisualizeBuffer)
        || view.parallel
        || view.mesh_edges
        || view.material_preview.is_some()
        || view.preview_program.is_some()
        || (!deferred && (view.selected.is_some() || !view.additional_selected.is_empty()))
        || r.width() <= 0
        || r.height() <= 0
        || r.min.x < 0
        || r.min.y < 0
    {
        return Ok(None);
    }
    if world.geometry.is_none() {
        return Ok(None);
    }
    let channel = if deferred {
        Channel::Deferred
    } else {
        match view.buffer {
            Source::BaseColor => Channel::BaseColor,
            Source::MaterialAO => Channel::MaterialAO,
            Source::WorldNormal => Channel::WorldNormal,
            Source::Metallic => Channel::Metallic,
            Source::Specular => Channel::Specular,
            Source::Roughness => Channel::Roughness,
        }
    };
    let mut draw_index = 0u32;
    let (mut transform, world_to_clip, view_size_inv) = view_projection_and_size(
        view,
        [r.min.x, r.min.y, r.max.x, r.max.y],
        [r.width().max(1) as u32, r.height().max(1) as u32],
    );
    let decal_view_to_clip = transform;
    let volume = FConvexVolume::from_projection(transform, view.origin);
    let mut resident = mesh_draw_commands::FMeshDrawCommandBuilder::default();
    let mut transient = mesh_draw_commands::FMeshDrawCommandBuilder::default();
    let mut moving_keys = Vec::new();
    let mut moving = Vec::new();
    let mut draws = Vec::new();
    let mut keys = Vec::new();
    for entry in view.primitives(world) {
        let (i, actor, cast_shadow) = (entry.owner, entry.actor, entry.cast_shadow);
        let Some(shape) = entry.mesh else {
            return Ok(None);
        };
        if shape.is_distance_culled(view.origin) {
            timings.culled_primitives += 1;
            continue;
        }
        let batches = shape
            .batches(view.surface_override.is_some())
            .enumerate()
            .filter(|(_, b)| view.surface_override.is_some() || !b.is_volume());
        let first = draw_index;
        let submitted =
            u32::try_from(batches.clone().count()).map_err(|e| format!("Draw count: {e}"))?;
        draw_index = draw_index
            .checked_add(submitted)
            .ok_or("Draw index overflow")?;
        let (center, size) = shape.render_bounds();
        let visible = volume.intersects(center, size);
        if !visible {
            timings.culled_primitives += 1;
            if !deferred {
                continue;
            }
        }
        for (index, (ordinal, batch)) in batches.enumerate() {
            if batch.is_empty() {
                continue;
            }
            let mut material = if let Some(inputs) = view.surface_override {
                FMeshMaterialShader::uniform(inputs)
            } else {
                let Some(resource) = batch.resource() else {
                    if primary {
                        timings.base_pass_fallback =
                            Some(format!("{} section {ordinal} has no material", actor.label));
                    }
                    return Ok(None);
                };
                if let Some(program) = &resource.program {
                    use ue_engine::material_compiler::{EBlendMode, EMaterialDomain};
                    if program.domain == EMaterialDomain::DeferredDecal {
                        continue;
                    }
                    if !deferred
                        && matches!(
                            program.blend,
                            EBlendMode::Additive | EBlendMode::Translucent | EBlendMode::Modulate
                        )
                    {
                        continue;
                    }
                    let Some(shader) = processor
                        .material(program, channel)
                        .map_err(|e| format!("Primitive {i} material: {e}"))?
                    else {
                        if primary {
                            timings.base_pass_fallback = Some(format!(
                                "{} section {ordinal} shader unavailable",
                                actor.label
                            ));
                        }
                        return Ok(None);
                    };
                    shader
                } else {
                    FMeshMaterialShader::uniform(resource.inputs)
                }
            };
            if deferred && material.pixel_shader.is_none() {
                let Some(shader) = processor
                    .deferred_uniform(material.inputs)
                    .map_err(|e| format!("Uniform primitive {i}: {e}"))?
                else {
                    timings.base_pass_fallback = Some(format!(
                        "{} section {ordinal} constant shader unavailable",
                        actor.label
                    ));
                    return Ok(None);
                };
                material = shader;
            }
            let tangent_space = material
                .pixel_shader
                .as_ref()
                .is_some_and(|code| code.tangent_space);
            let primitive = first + index as u32 + 1;
            let transient = deferred && batch.is_transient();
            if deferred {
                let target = if transient {
                    &mut moving_keys
                } else {
                    &mut keys
                };
                target.push(FDrawKey {
                    mesh: shape.render_id(),
                    vertex_clock: batch
                        .has_dynamic_displacement()
                        .then(|| {
                            batch.vertex_view_key(
                                clock,
                                view.origin,
                                [view.right, view.up, view.forward],
                            )
                        })
                        .flatten(),
                    revision: if transient {
                        shape.position_revision()
                    } else {
                        batch.resident_revision()
                    },
                    inputs: [
                        material.inputs.base_color[0],
                        material.inputs.base_color[1],
                        material.inputs.base_color[2],
                        material.inputs.metallic,
                        material.inputs.specular,
                        material.inputs.roughness,
                    ]
                    .map(f32::to_bits),
                    primitive,
                    extra_uv: material
                        .pixel_shader
                        .as_ref()
                        .map_or([0; 7], |s| s.extra_uv),
                    vertex_color: material
                        .pixel_shader
                        .as_ref()
                        .is_some_and(|shader| shader.vertex_color),
                    tangent: tangent_space,
                    two_sided: batch.resource().is_some_and(|s| s.two_sided),
                    uv: material.uses_uv(),
                    triangles: batch.triangles().len(),
                });
            }
            let list = if transient { &mut moving } else { &mut draws };
            list.push((
                i,
                batch,
                primitive,
                material,
                tangent_space,
                visible,
                cast_shadow && batch.text_ray_shadow().unwrap_or(true),
            ));
        }
    }
    let static_count = draws.len();
    draws.append(&mut moving);
    let mut retained = Vec::new();
    let cached = if deferred {
        processor
            .deferred_stream
            .take()
            .filter(|s| s.retained_draws(&keys, &mut retained))
    } else {
        None
    };
    let mut shadows = if deferred {
        shadow_setup::setup(
            world,
            view,
            transform[3][2],
            lights,
            cached.as_ref().map_or(view.origin, |stream| stream.origin),
        )
        .map_err(|e| format!("Shadow projections: {e}"))?
    } else {
        rhi::FRHIShadowAtlas::default()
    };
    if cached.is_some() && !retained.is_empty() {
        shadows.animated = true;
    }
    let volumes = shadow_setup::volumes(
        view,
        &shadows,
        cached.as_ref().map_or(view.origin, |stream| stream.origin),
        lights,
    );
    let mut ranges = Vec::new();
    let mut resident_fallback = 0usize;
    let mut first_dynamic = None;
    let origin = cached.as_ref().map_or(view.origin, |stream| stream.origin);
    let cache_motion = deferred && !moving_keys.is_empty() && world.mesh_particles.is_empty();
    let previous_motion = processor
        .moving_stream
        .take()
        .filter(|stream| cache_motion && stream.origin == origin && stream.keys == moving_keys);
    let mut moving_ranges = Vec::new();
    for (index, (i, batch, primitive, mut material, tangent_space, visible, cast_shadow)) in
        draws.into_iter().enumerate()
    {
        let selected = deferred && visible && view.is_selected(i);
        let custom_depth_stencil = if deferred && visible {
            batch.custom_depth_stencil()
        } else {
            None
        };
        let caster = cast_shadow
            && !shadows.projections.is_empty()
            && material
                .pixel_shader
                .as_ref()
                .is_some_and(|shader| shader.attachment == 3);
        let mut depth = if selected || caster || custom_depth_stencil.is_some() {
            let source = if view.surface_override.is_some() {
                None
            } else {
                batch.resource().and_then(|r| r.program.as_ref())
            };
            if caster
                && source.is_some_and(|p| {
                    p.opacity_output.is_some() && p.instructions.iter().any(|op| op[0] == 29.)
                })
            {
                shadows.animated = true;
            }
            Some(
                processor
                    .selection_depth(source)
                    .map_err(|e| format!("Depth primitive {primitive}: {e}"))?,
            )
        } else {
            None
        };
        let mut card_shader = if primary
            && deferred
            && view.post_process.lumen_hardware_ray_tracing
            && view.surface_override.is_none()
            && !batch.is_transient()
            && let Some(resource) = batch.resource()
        {
            processor
                .card_material(resource)
                .map_err(|e| format!("Card capture primitive {primitive}: {e}"))?
        } else {
            None
        };
        for shader in [&mut material.pixel_shader, &mut depth, &mut card_shader] {
            push_tail_uniforms(shader, batch, world_to_clip, view_size_inv);
        }
        let custom_depth = custom_depth_stencil.and_then(|s| depth.clone().map(|c| (s, c)));
        let selection_depth = depth.clone().filter(|_| selected);
        let shadow_depth = depth.filter(|_| caster);
        let translucent_distance = if material
            .pixel_shader
            .as_ref()
            .is_some_and(|s| matches!(s.attachment, 4 | 7))
        {
            let (center, _) = batch.bounds().unwrap_or_else(|| batch.mesh.render_bounds());
            Some(
                center
                    .iter()
                    .zip(view.origin)
                    .map(|(v, o)| (v - o) * (v - o))
                    .sum::<f32>(),
            )
        } else {
            None
        };
        let dynamic = index >= static_count;
        if dynamic {
            first_dynamic.get_or_insert(sections.len());
            if caster || (cast_shadow && batch.has_dynamic_displacement()) {
                shadows.animated = true;
            }
        }
        let reuse = if dynamic {
            previous_motion.as_ref().map(|s| (s, index - static_count))
        } else {
            cached
                .as_ref()
                .map(|s| (s, retained.get(index).copied().unwrap_or(index)))
        };
        if let Some((stream, slot)) = reuse {
            let command = &stream.ranges[slot];
            let (first, count) = command.range();
            if count != 0 {
                if translucent_distance.is_some() {
                    timings.translucent_triangles += count as usize / 3;
                }
                if caster {
                    shadow_setup::casters(
                        &mut shadows,
                        &volumes,
                        command,
                        stream.origin,
                        sections.len(),
                        timings,
                    );
                }
                sections.push(rhi::FRHIGBufferSection {
                    card_ranges: command.card_ranges.clone(),
                    primitive,
                    receives_decals: batch.receives_decals(),
                    card_shader,
                    nanite: deferred && translucent_distance.is_none() && batch.uses_nanite(),
                    shadow_depth,
                    selection_depth,
                    custom_depth,
                    translucent_distance,
                    spans: command.main_spans(&volume, stream.origin, visible),
                    first,
                    count,
                    vertex_bounds: batch.wpo_bounds().map(|(c, radius)| {
                        (std::array::from_fn(|k| c[k] - stream.origin[k]), radius)
                    }),
                    pixel_shader: material.pixel_shader,
                    textures: material.textures,
                });
            }
            continue;
        }
        let shape = batch.mesh;
        let vertex_color = material
            .pixel_shader
            .as_ref()
            .is_some_and(|shader| shader.vertex_color);
        let inputs = material.inputs;
        let vertices = if dynamic {
            &mut transient
        } else {
            &mut resident
        };
        let start = vertices.len();
        let properties = [
            inputs.metallic,
            inputs.specular,
            inputs.roughness,
            1. / 255.,
        ];
        let fallback_len = if !dynamic { batch.fallback_count() } else { 0 };
        vertices
            .reserve(batch.triangles().len() + fallback_len)
            .map_err(|e| format!("Reserve GBuffer primitive {i}: {e}"))?;
        let mut card_ranges = Vec::new();
        let mut main_ranges = Vec::new();
        let mut shadow_ranges = Vec::new();
        let two_sided = batch.resource().is_some_and(|surface| surface.two_sided);
        let mut vertex_factory =
            batch.dynamic_vertices(view.origin, [view.right, view.up, view.forward], clock);
        let mut dynamic_uvs =
            batch.dynamic_customized_uvs(view.origin, [view.right, view.up, view.forward], clock);
        let mut push_face = |vertices: &mut mesh_draw_commands::FMeshDrawCommandBuilder,
                             material: &mut super::mesh_pass::FMeshMaterialShader,
                             face: ue_engine::mesh::Triangle,
                             raw_normals: Option<ue_engine::mesh::Triangle>,
                             uv0: Option<[[f32; 2]; 3]>,
                             frame: Option<ue_engine::mesh::FTangentTriangle>,
                             colors: Option<[[u8; 4]; 3]>,
                             extra: Option<[[f32; 4]; 3]>,
                             extended: Option<[[[f32; 4]; 3]; 3]>|
         -> Result<Option<u32>, String> {
            let Some(flat) = geometric_normal(face) else {
                return Ok(None);
            };
            let normals = raw_normals
                .unwrap_or([flat; 3])
                .map(|n| if n == [0.; 3] { flat } else { n });
            let coords = [0, 1, 2].map(|c| material.coordinates(uv0.map(|u| u[c])));
            let [Some(c0), Some(c1), Some(c2)] = coords else {
                return Ok(Some(u32::MAX));
            };
            let resolved_coords = [c0, c1, c2];
            let interpolants = if tangent_space {
                match frame {
                    Some(f) => Some(f),
                    None if deferred => Some(triangle_basis(face, uv0, normals)),
                    None => return Err("Missing tangent basis".into()),
                }
            } else if extra.is_some() {
                extra
            } else {
                colors.map(|rgba| rgba.map(|v| v.map(|c| f32::from(c) / 255.)))
            };
            // Varying normals need the material shader's per-pixel normalization after interpolation.
            if material.pixel_shader.is_none()
                && matches!(channel, Channel::WorldNormal)
                && (normals[0] != normals[1] || normals[1] != normals[2])
            {
                let Some(shader) = processor
                    .smooth_normals()
                    .map_err(|e| format!("Primitive {i} normals: {e}"))?
                else {
                    return Err("Missing smooth normal shader".into());
                };
                material.pixel_shader = Some(shader);
            }
            let first = vertices.len() as u32;
            for (corner, (position, normal)) in face.into_iter().zip(normals).enumerate() {
                vertices.push_extended(
                    rhi::FGBufferVertex {
                        primitive,
                        coordinates: resolved_coords[corner],
                        position: std::array::from_fn(|axis| position[axis] - origin[axis]),
                        normal,
                        // Translated material passes reuse the property slot for the primary attribute.
                        properties: interpolants.map_or(properties, |basis| basis[corner]),
                        base_color: inputs.base_color,
                        vertex_color: colors.map_or([255; 4], |rgba| rgba[corner]),
                        extra_uv: extra.map_or([0.; 4], |uvs| uvs[corner]),
                    },
                    extended.map(|uvs| uvs[corner]),
                );
            }
            Ok(Some(first))
        };
        for triangle in batch.triangles() {
            let corner_uvs = (!vertex_factory.is_none() || !dynamic_uvs.is_empty())
                .then(|| shape.vertex_uvs(triangle));
            let base_face = shape.faces()[triangle];
            let raw_normals = shape.normals().get(triangle).copied();
            let raw_tangents = shape.tangents().get(triangle).copied();
            let raw_colors = shape.vertex_colors(triangle);
            let face = if let Some(factory) = vertex_factory.as_mut() {
                factory
                    .triangle(
                        base_face,
                        raw_normals,
                        raw_tangents,
                        corner_uvs.unwrap_or_default(),
                        Some(raw_colors),
                    )
                    .map_err(|e| format!("Displace primitive {i} triangle {triangle}: {e}"))?
            } else {
                shape.render_faces()[triangle]
            };
            let mut resolve_channel = |index: u8| -> Result<Option<[[f32; 2]; 3]>, String> {
                if let Some((_, uv_factory)) = dynamic_uvs.iter_mut().find(|(ch, _)| *ch == index) {
                    let uv = uv_factory
                        .uv_triangle(
                            base_face,
                            raw_normals,
                            raw_tangents,
                            corner_uvs.unwrap_or_default(),
                            Some(raw_colors),
                        )
                        .map_err(|e| {
                            format!("Dynamic UV {index} primitive {i} triangle {triangle}: {e}")
                        })?;
                    return Ok(Some(uv));
                }
                Ok(shape.texture_channel(index).get(triangle).copied())
            };
            let uv0 = resolve_channel(0)?;
            let mut extra = None;
            let mut extended = None;
            if let Some(channels) = material
                .pixel_shader
                .as_ref()
                .filter(|s| s.extra_uv[0] != 0)
                .map(|s| s.extra_uv)
            {
                let mut pairs = [[[0.; 2]; 3]; 7];
                for (slot, ch) in channels.into_iter().enumerate() {
                    if ch != 0 {
                        pairs[slot] = resolve_channel(ch)?.unwrap_or_default();
                    }
                }
                let pack = |s: usize| {
                    std::array::from_fn(|k| {
                        let (a, b) = (pairs[s][k], pairs[s + 1][k]);
                        [a[0], a[1], b[0], b[1]]
                    })
                };
                extra = Some(pack(0));
                if channels[2] != 0 {
                    let (r1, r2) = (pack(2), pack(4));
                    let r3: [[f32; 4]; 3] =
                        std::array::from_fn(|k| [pairs[6][k][0], pairs[6][k][1], 0., 0.]);
                    extended = Some(std::array::from_fn(|k| [r1[k], r2[k], r3[k]]));
                }
            }
            let colors = vertex_color.then(|| shape.vertex_colors(triangle));
            let frame = tangent_space
                .then(|| shape.tangent_frame(triangle))
                .flatten();
            let Some(first) = (match push_face(
                &mut *vertices,
                &mut material,
                face,
                shape.normals().get(triangle).copied(),
                uv0,
                frame,
                colors,
                extra,
                extended,
            ) {
                Ok(v) => v,
                Err(_) => return Ok(None),
            }) else {
                continue;
            };
            if first == u32::MAX {
                if primary {
                    timings.base_pass_fallback =
                        Some(format!("{} triangle {triangle} missing UV0", shape.package));
                }
                return Ok(None);
            }
            let owner = shape.card_instance(triangle);
            let policy = owner.and_then(|instance| shape.raster_policy(instance, triangle));
            let reverse = policy.is_some_and(|p| p.reverse);
            if policy.is_none_or(|p| p.main_pass) {
                let mode = if policy.is_some() {
                    rhi::ERasterizerCullMode::for_mesh(two_sided, reverse)
                } else {
                    rhi::ERasterizerCullMode::None
                };
                let facing = rhi::ECardMaterialFacing::for_mesh(
                    two_sided,
                    policy.is_some_and(|p| p.negative_determinant),
                );
                rhi::FRHIMeshDrawSpan::append(&mut main_ranges, first..first + 3, mode, facing);
            }
            if fallback_len == 0
                && let Some(instance) = owner
                && !dynamic
                && policy.is_some_and(|p| p.capture)
            {
                let mode = rhi::ERasterizerCullMode::for_mesh(two_sided, reverse);
                let negative_determinant = policy.is_some_and(|p| p.negative_determinant);
                mesh_draw_commands::FMeshDrawCommand::track_card(
                    &mut card_ranges,
                    instance,
                    first,
                    mode,
                    negative_determinant,
                );
            }
            if cast_shadow && policy.is_none_or(|p| p.cast_shadow) {
                let double = two_sided || policy.is_some_and(|p| p.force_two_sided_shadow);
                let mode = rhi::ERasterizerCullMode::for_mesh(double, reverse);
                rhi::FRHIMeshDrawSpan::append(
                    &mut shadow_ranges,
                    first..first + 3,
                    mode,
                    rhi::ECardMaterialFacing::Single,
                );
            }
        }
        let fallback_extra = material
            .pixel_shader
            .as_ref()
            .is_some_and(|s| s.extra_uv[0] != 0)
            .then_some([[0.; 4]; 3]);
        let before_fallback = vertices.len();
        for slot in 0..fallback_len {
            let Some(fb) = batch.fallback_triangle(slot) else {
                continue;
            };
            let policy = fb.instance.and_then(|instance| {
                shape
                    .card_start(instance)
                    .and_then(|s| shape.raster_policy(instance, s))
            });
            if let (Some(instance), Some(policy)) = (fb.instance, policy)
                && policy.capture
            {
                let Ok(Some(first)) = push_face(
                    &mut *vertices,
                    &mut material,
                    fb.face,
                    Some(fb.normals),
                    fb.uv0,
                    None,
                    vertex_color.then_some([[255; 4]; 3]),
                    fallback_extra,
                    None,
                ) else {
                    continue;
                };
                if first == u32::MAX {
                    continue;
                }
                let mode = rhi::ERasterizerCullMode::for_mesh(two_sided, policy.reverse);
                mesh_draw_commands::FMeshDrawCommand::track_card(
                    &mut card_ranges,
                    instance,
                    first,
                    mode,
                    policy.negative_determinant,
                );
            }
        }
        if !dynamic {
            resident_fallback += (vertices.len() - before_fallback) / 3;
        }
        let mut command = vertices.command(start, deferred);
        command.card_ranges = card_ranges;
        command.main_ranges = main_ranges;
        command.shadow_ranges = shadow_ranges;
        let (first, count) = command.range();
        if count != 0 {
            if translucent_distance.is_some() {
                timings.translucent_triangles += count as usize / 3;
            }
            if caster {
                shadow_setup::casters(
                    &mut shadows,
                    &volumes,
                    &command,
                    origin,
                    sections.len(),
                    timings,
                );
            }
            sections.push(rhi::FRHIGBufferSection {
                card_ranges: command.card_ranges.clone(),
                primitive,
                receives_decals: batch.receives_decals(),
                card_shader,
                nanite: deferred && translucent_distance.is_none() && batch.uses_nanite(),
                shadow_depth,
                selection_depth,
                custom_depth,
                translucent_distance,
                first,
                count,
                spans: command.main_spans(&volume, origin, visible),
                vertex_bounds: batch
                    .wpo_bounds()
                    .map(|(c, radius)| (std::array::from_fn(|k| c[k] - origin[k]), radius)),
                textures: material.textures,
                pixel_shader: material.pixel_shader,
            });
        }
        if !dynamic {
            ranges.push(command)
        } else if cache_motion {
            moving_ranges.push(command)
        }
    }
    if deferred && !world.mesh_particles.is_empty() {
        first_dynamic.get_or_insert(sections.len());
        let mut collector = particles::FMeshParticleCollector {
            origin,
            view,
            vertices: &mut transient,
            sections: &mut sections,
            processor,
            timings,
        };
        collector
            .submit(&world.mesh_particles, draw_index)
            .map_err(|e| format!("Mesh particle draws: {e}"))?;
    }
    let mut dynamic_geometry = if let Some(first_section) = first_dynamic {
        let geometry = if let Some(stream) = previous_motion {
            let buffer = stream.geometry.clone();
            processor.moving_stream = Some(stream);
            Some(buffer)
        } else if transient.len() != 0 {
            let geometry = std::sync::Arc::new(transient.finish());
            if cache_motion {
                processor.moving_stream = Some(FDeferredStream {
                    keys: moving_keys,
                    ranges: moving_ranges,
                    origin,
                    geometry: geometry.clone(),
                    card_fallback_triangles: 0,
                });
            }
            Some(geometry)
        } else {
            None
        };
        geometry.map(|geometry| rhi::FRHIDynamicGeometry {
            first_section,
            geometry,
        })
    } else {
        None
    };
    for section in &sections {
        timings.raster_draws += section.spans.len();
        timings.raster_triangles += section
            .spans
            .iter()
            .map(|span| span.indices.len() / 3)
            .sum::<usize>();
    }
    let mut geometry = if let Some(stream) = cached {
        stream.rebase(view, &mut transform);
        timings.card_fallback_triangles = stream.card_fallback_triangles;
        let vertices = stream.geometry.clone();
        processor.deferred_stream = Some(stream);
        vertices
    } else {
        timings.card_fallback_triangles = resident_fallback;
        let vertices = std::sync::Arc::new(resident.finish());
        if deferred {
            processor.deferred_stream = Some(FDeferredStream {
                keys,
                ranges,
                origin: view.origin,
                geometry: vertices.clone(),
                card_fallback_triangles: resident_fallback,
            });
        }
        vertices
    };
    if geometry.indices.is_empty() {
        let Some(dynamic) = dynamic_geometry.take() else {
            return Ok(None);
        };
        geometry = dynamic.geometry;
    }
    timings.dynamic_triangles = dynamic_geometry
        .as_ref()
        .map_or(0, |d| d.geometry.indices.len() / 3);
    if [view.focal, view.focal_y()]
        .into_iter()
        .any(|v| !v.is_finite() || v <= 0.)
    {
        return Err("Invalid perspective focal length".into());
    }
    let cx = f64::from(view.center[0] - r.min.x as f32);
    let cy = f64::from(view.center[1] - r.min.y as f32);
    let [right, up, forward] = view.view_axes();
    let [x, y] = view.projection_scale();
    let mut inverse = [[0.; 4]; 4];
    for axis in 0..3 {
        let dx = right[axis] * 2. / (x * f64::from(view.rect.width()));
        let dy = -up[axis] * 2. / (y * f64::from(view.rect.height()));
        inverse[0][axis] = dx as f32;
        inverse[1][axis] = dy as f32;
        inverse[3][axis] = (forward[axis] - cx * dx - cy * dy) as f32;
    }
    inverse[2][3] = transform[3][2].recip();
    timings.shadow_faces += shadows.projections.len();
    let editor_triangles = if deferred {
        super::simple_elements::FBatchedElements::arrows(view, world, origin)
    } else {
        Vec::new()
    };
    let (decals, receives_decals_mask) = if deferred && view.surface_override.is_none() {
        let scale = view.projection_scale();
        super::decal_rendering::collect(
            view,
            world,
            processor,
            &super::decal_rendering::FDecalViewInfo {
                time: clock[0],
                proj_scale_max: scale[0].max(scale[1]) as f32,
                view_to_clip: decal_view_to_clip,
                world_to_clip,
                view_size_inv,
                volume: &volume,
                sections: &sections,
            },
        )
        .map_err(|e| format!("Collect deferred decals: {e}"))?
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(Some(rhi::FRHIBasePass {
        decals,
        receives_decals_mask,
        geometry_origin: origin,
        card_capture: Default::default(),
        editor_triangles,
        dynamic_geometry,
        shadows,
        sv_position_to_translated_world: inverse,
        clock,
        origin: view.origin,
        right: view.right,
        up: view.up,
        forward: view.forward,
        sections,
        rect: [
            r.min.x as u32,
            r.min.y as u32,
            r.width() as u32,
            r.height() as u32,
        ],
        transform,
        geometry,
        channel,
    }))
}
