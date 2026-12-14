use super::{FConvexVolume, mesh_draw_commands::FMeshDrawCommand};
use crate::light_rendering::FLocalLightSceneProxy;
use rhi::{FRHIProjectedShadow, FRHIShadowAtlas, FRHIShadowDraw};

#[path = "ShadowSetup/DirectionalLight.rs"]
mod directional;

const NEAR: f32 = 0.1;
const MAX_EXTENT: u32 = 4096;
const MIN_RESOLUTION: u32 = 32;
type Vector = [f32; 3];

/// Select the face coordinate frame in positive and negative X, Y and Z order.
fn cube_axes(face: usize) -> [Vector; 3] {
    let x = [1., 0., 0.];
    let y = [0., 1., 0.];
    let z = [0., 0., 1.];
    let neg = |v: Vector| v.map(|n| -n);
    match face {
        0 => [neg(z), y, x],
        1 => [z, y, neg(x)],
        2 => [x, neg(z), y],
        3 => [x, z, neg(y)],
        4 => [x, y, z],
        _ => [neg(x), y, neg(z)],
    }
}

/// Transform camera-relative stream vertices directly into a reversed-Z light frustum.
fn projection(origin: Vector, light: Vector, axes: [Vector; 3], scale: f32) -> [[f32; 4]; 4] {
    let [right, up, forward] = axes;
    let mut matrix = [[0.; 4]; 4];
    for i in 0..3 {
        matrix[i] = [right[i] * scale, up[i] * scale, 0., forward[i]];
    }
    matrix[3] = std::array::from_fn(|column| {
        (0..3)
            .map(|i| (origin[i] - light[i]) * matrix[i][column])
            .sum()
    });
    matrix[3][2] = NEAR;
    matrix
}

#[derive(Default, Clone, Copy)]
struct FShadowLayout {
    x: u32,
    y: u32,
    height: u32,
    width: u32,
}

impl FShadowLayout {
    /// Reserve an entire cube together so no light ever receives a partial projection.
    fn place(&mut self, size: u32, faces: usize) -> Option<Vec<[u32; 3]>> {
        let mut next = *self;
        let mut rects = Vec::with_capacity(faces);
        for _ in 0..faces {
            if next.x + size > MAX_EXTENT {
                next.x = 0;
                next.y = next.height;
            }
            if next.y + size > MAX_EXTENT {
                return None;
            }
            rects.push([next.x, next.y, size]);
            next.x += size;
            next.width = next.width.max(next.x);
            next.height = next.height.max(next.y + size);
        }
        *self = next;
        Some(rects)
    }
}

/// Allocate one perspective view per spot and six for each omnidirectional light.
pub(super) fn setup(
    world: &ue_engine::UWorld,
    view: &ue_engine::FSceneView,
    near_clip: f32,
    lights: &[FLocalLightSceneProxy],
    origin: Vector,
) -> Result<FRHIShadowAtlas, String> {
    let mut atlas = FRHIShadowAtlas::default();
    let mut layout = FShadowLayout::default();
    let cascades = directional::allocate(&mut layout, world, view, origin, near_clip)
        .map_err(|e| format!("Directional shadow allocation: {e}"))?;
    for (index, light) in lights.iter().enumerate() {
        if !light.shadows
            || !light.inv_radius.is_finite()
            || light.inv_radius <= 0.
            || light.inv_radius * NEAR >= 1.
        {
            continue;
        }
        let spot = light.cone[1] > 0.;
        let faces = if spot { 1 } else { 6 };
        let mut size = 1 << (light.shadow_resolution as u32).max(MIN_RESOLUTION).ilog2();
        let rects = loop {
            if let Some(rects) = layout.place(size, faces) {
                break rects;
            }
            if size == MIN_RESOLUTION {
                break Vec::new();
            }
            size /= 2;
        };
        let cosine = light.cone[0];
        let scale = if spot {
            cosine / (1. - cosine * cosine).sqrt()
        } else {
            1.
        };
        if !scale.is_finite() || scale <= 0. {
            return Err(format!("Invalid shadow cone for light {index}"));
        }
        for (face, rect) in rects.into_iter().enumerate() {
            let axes = if spot {
                [light.vertical.map(|v| -v), light.lateral, light.forward]
            } else {
                cube_axes(face)
            };
            let transform = projection(origin, light.position, axes, scale);
            if transform.as_flattened().iter().any(|v| !v.is_finite()) {
                return Err(format!("Non-finite shadow matrix {index} face {face}"));
            }
            atlas.projections.push(FRHIProjectedShadow {
                cascade: None,
                light: index,
                origin: light.position,
                axes,
                near: NEAR,
                scale,
                transform,
                rect,
                draws: Vec::new(),
            });
        }
    }
    atlas.projections.extend(cascades);
    atlas.extent = [layout.width, layout.height];
    Ok(atlas)
}

/// Extract independent caster volumes instead of using the camera's visibility results.
pub(super) fn volumes(
    view: &ue_engine::FSceneView,
    atlas: &FRHIShadowAtlas,
    origin: Vector,
    lights: &[FLocalLightSceneProxy],
) -> Vec<FConvexVolume> {
    atlas
        .projections
        .iter()
        .map(|face| {
            if let Some(split) = &face.cascade {
                let mut volume = FConvexVolume::orthographic(face.transform, origin);
                volume.restrict_casters(view, split, face.axes[2]);
                return volume;
            }
            FConvexVolume::light_projection(
                face.transform,
                origin,
                lights[face.light].inv_radius.recip(),
            )
        })
        .collect()
}

/// Retain compact draw spans for each intersected shadow face.
pub(super) fn casters(
    atlas: &mut FRHIShadowAtlas,
    volumes: &[FConvexVolume],
    command: &FMeshDrawCommand,
    origin: Vector,
    section: usize,
    timings: &mut crate::FRenderTimings,
) {
    for (face, volume) in atlas.projections.iter_mut().zip(volumes) {
        let spans = command.visible(volume, origin, true);
        if spans.is_empty() {
            continue;
        }
        timings.shadow_triangles += spans.iter().map(|span| span.len() / 3).sum::<usize>();
        face.draws.push(FRHIShadowDraw { section, spans });
    }
}
