use super::mesh_pass::FMeshPassProcessor;
use rhi::FRHIDecalDraw;
use ue_core::transform::FTransform;
use ue_engine::{FSceneView, UWorld, decal_scene_proxy::FDecalSceneProxy};

/// Multiply two row-major 4x4 matrices matching row-vector clip transformation.
fn mul4x4(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c]
        })
    })
}

/// Extract forward or inverse 3x4 affine transform rows matching MaterialUniforms layout.
fn affine_rows(t: FTransform, inverse: bool) -> [[f32; 4]; 3] {
    let zero = [0.; 3];
    let origin = if inverse {
        t.inverse_position(zero)
    } else {
        t.position(zero)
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

/// Append view-dependent and object transform uniforms matching FHLSLMaterialTranslator slots.
fn push_decal_tail_uniforms(
    shader: &mut rhi::FRHIMaterialShader,
    proxy: &FDecalSceneProxy,
    world_transform: FTransform,
    world_to_clip: [[f32; 4]; 4],
    view_size_inv: [f32; 4],
) {
    if shader.object_bounds {
        let c = proxy.bounds_center.map(|v| v as f32);
        shader
            .uniforms
            .push([c[0], c[1], c[2], proxy.bounds_radius]);
    }
    if shader.world_to_clip {
        shader.uniforms.extend(world_to_clip);
    }
    if shader.view_size {
        shader.uniforms.push(view_size_inv);
    }
    if shader.world_to_local {
        shader.uniforms.extend(affine_rows(world_transform, true));
    }
    if shader.local_to_world {
        shader.uniforms.extend(affine_rows(world_transform, false));
    }
}

/// Check whether any GBuffer section opted into decal projection suppression.
fn build_receives_mask(sections: &[rhi::FRHIGBufferSection]) -> Vec<u32> {
    let max_pid = sections.iter().map(|s| s.primitive).max().unwrap_or(0) as usize;
    let mut mask = vec![!0u32; max_pid.div_ceil(32).max(1)];
    for section in sections {
        if section.primitive > 0 && !section.receives_decals {
            let id = (section.primitive - 1) as usize;
            mask[id >> 5] &= !(1u32 << (id & 31));
        }
    }
    mask
}

/// Per-view transforms, frustum bounds, and GBuffer sections needed to collect decals.
pub(super) struct FDecalViewInfo<'a> {
    pub time: f32,
    pub proj_scale_max: f32,
    pub view_to_clip: [[f32; 4]; 4],
    pub world_to_clip: [[f32; 4]; 4],
    pub view_size_inv: [f32; 4],
    pub volume: &'a super::base_pass::volume::FConvexVolume,
    pub sections: &'a [rhi::FRHIGBufferSection],
}

/// Evaluate visibility, fades, and GPU uniforms for one projected decal component.
fn evaluate_decal_entry(
    index: usize,
    component: &ue_engine::decal_component::UDecalComponent,
    view: &FSceneView,
    processor: &mut FMeshPassProcessor,
    info: &FDecalViewInfo<'_>,
) -> Result<Option<(i32, usize, usize, FRHIDecalDraw)>, String> {
    let Some(program) = &component.material_program else {
        return Ok(None);
    };
    let proxy = FDecalSceneProxy::from_component(component);
    let center = proxy.bounds_center.map(|v| v as f32);
    if !proxy.visible || !info.volume.intersects(center, proxy.bounds_extent) {
        return Ok(None);
    }
    let lifetime_opacity = proxy.lifetime_opacity(info.time);
    let screen_size_fade = proxy.screen_size_fade(view.origin, info.proj_scale_max);
    if lifetime_opacity <= 1e-4 || screen_size_fade <= 1e-4 {
        return Ok(None);
    }
    let Some(mut shader) = processor
        .decal_material(program)
        .map_err(|e| format!("Decal {index} shader: {e}"))?
    else {
        return Ok(None);
    };
    if shader.object_bounds
        || shader.world_to_clip
        || shader.view_size
        || shader.world_to_local
        || shader.local_to_world
    {
        push_decal_tail_uniforms(
            std::sync::Arc::make_mut(&mut shader),
            &proxy,
            component.world_transform,
            info.world_to_clip,
            info.view_size_inv,
        );
    }
    let box_matrix = proxy.box_to_translated_world(view.origin);
    let draw = FRHIDecalDraw {
        matrix: mul4x4(box_matrix, info.view_to_clip),
        world_to_decal: proxy.translated_world_to_decal(view.origin),
        color: proxy.decal_color,
        lifetime_opacity,
        screen_size_fade,
        determinant_negative: proxy.determinant_negative,
        shader,
    };
    let key = std::sync::Arc::as_ptr(program) as usize;
    Ok(Some((proxy.sort_order, key, index, draw)))
}

/// Collect, frustum-cull, and sort visible projected decals for BeforeLighting rendering.
pub(super) fn collect(
    view: &FSceneView,
    world: &UWorld,
    processor: &mut FMeshPassProcessor,
    info: &FDecalViewInfo<'_>,
) -> Result<(Vec<FRHIDecalDraw>, Vec<u32>), String> {
    let Some(partition) = &world.partition else {
        return Ok((Vec::new(), Vec::new()));
    };
    if partition.decals.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut entries = Vec::<(i32, usize, usize, FRHIDecalDraw)>::new();
    for (index, component) in partition.decals.iter().enumerate() {
        if let Some(entry) = evaluate_decal_entry(index, component, view, processor, info)? {
            entries.push(entry);
        }
    }
    if entries.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    entries.sort_by_key(|a| (a.0, a.1, a.2));
    let draws = entries.into_iter().map(|(_, _, _, draw)| draw).collect();
    let mask = build_receives_mask(info.sections);
    Ok((draws, mask))
}
