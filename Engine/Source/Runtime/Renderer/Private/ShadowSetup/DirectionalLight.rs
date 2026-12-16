use super::{FShadowLayout, Vector};
use rhi::{FRHIProjectedShadow, FRHIShadowCascade};
use ue_engine::{FSceneView, UWorld, directional_light::UDirectionalLightComponent};

const MAX_CASCADES: u32 = 10;
const DEFAULT_TILE: u32 = 1024;

struct FSplit {
    start: f32,
    end: f32,
    fade: f32,
}

struct FDirectionalShadowView {
    axes: [Vector; 3],
    depth_min: f32,
    depth_max: f32,
    origin: Vector,
}

/// Compute a dot product in the translated coordinate system.
fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Construct a perpendicular axis from the least parallel world direction.
fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Reject zero-length directions before generating projection constants.
fn unit(v: Vector) -> Result<Vector, String> {
    let length = dot(v, v).sqrt();
    if !length.is_finite() || length <= f32::EPSILON {
        return Err(format!("Invalid light axis {v:?}"));
    }
    Ok(v.map(|x| x / length))
}

impl FDirectionalShadowView {
    /// Bound off-camera casters along the light axis using the complete visible component set.
    fn new(
        world: &UWorld,
        view: &FSceneView,
        light: &UDirectionalLightComponent,
        origin: Vector,
    ) -> Result<Self, String> {
        let forward =
            unit(light.direction.map(|n| -n)).map_err(|e| format!("Sun direction: {e}"))?;
        let basis = if forward[2].abs() < 0.99 {
            [0., 0., 1.]
        } else {
            [0., 1., 0.]
        };
        let right = unit(cross(basis, forward)).map_err(|e| format!("Sun right: {e}"))?;
        let up = cross(forward, right);
        let mut depth_min = f32::INFINITY;
        let mut depth_max = f32::NEG_INFINITY;
        if let Some(scene) = world.geometry.as_ref() {
            for (i, component) in scene.components.iter().enumerate() {
                let Some(mesh) = component else { continue };
                if !world.actors.get(i).is_some_and(|actor| actor.visible) || view.hidden(world, i)
                {
                    continue;
                }
                let (center, size) = mesh.render_bounds();
                let z = dot(forward, std::array::from_fn(|a| center[a] - origin[a]));
                let half = dot(forward.map(f32::abs), size.map(f32::abs)) * 0.5;
                depth_min = depth_min.min(z - half);
                depth_max = depth_max.max(z + half);
            }
        }
        Ok(Self {
            axes: [right, up, forward],
            depth_min,
            depth_max,
            origin,
        })
    }

    /// Snap the light-plane center and compute an enclosing orthographic projection.
    fn projection(
        &self,
        view: &FSceneView,
        split: &FSplit,
        size: u32,
    ) -> (Vector, f32, f32, [[f32; 4]; 4]) {
        let (center, radius) = split.bounds(view);
        let [right, up, forward] = self.axes;
        let step = 2. * radius / (size - 1) as f32;
        let snapped = |axis| {
            let absolute = dot(center, axis);
            (absolute / step).round() * step - dot(self.origin, axis)
        };
        let x = snapped(right);
        let y = snapped(up);
        let center_z = dot(forward, std::array::from_fn(|a| center[a] - self.origin[a]));
        let min = self.depth_min.min(center_z - radius);
        let max = self.depth_max.max(center_z + radius);
        let span = (max - min).max(1.);
        let z = (min + max) * 0.5;
        let scale = 2. / (size as f32 * step);
        let pivot =
            std::array::from_fn(|a| self.origin[a] + right[a] * x + up[a] * y + forward[a] * z);
        let mut matrix = [[0.; 4]; 4];
        for i in 0..3 {
            matrix[i] = [right[i] * scale, up[i] * scale, -forward[i] / span, 0.];
        }
        matrix[3] = [-x * scale, -y * scale, 0.5 + z / span, 1.];
        (pivot, scale, span, matrix)
    }
}

impl FSplit {
    /// Distribute view depth geometrically and overlap neighboring cascades at their far edges.
    fn ranges(light: &UDirectionalLightComponent, near: f32, editor: bool) -> Vec<Self> {
        let preview =
            editor && !light.movable && light.dynamic_shadow_distance_stationary_light <= 0.;
        let (end, count, exponent) = if preview {
            (200000., 4, 4_f32)
        } else {
            let end = if light.movable {
                light.dynamic_shadow_distance_movable_light
            } else {
                light.dynamic_shadow_distance_stationary_light
            };
            (
                end,
                light.dynamic_shadow_cascades.min(MAX_CASCADES),
                light.cascade_distribution_exponent,
            )
        };
        if count == 0 || end <= near {
            return Vec::new();
        }
        let weights = (0..count)
            .map(|i| exponent.powi(i as i32))
            .collect::<Vec<_>>();
        let unit = (end - near) / weights.iter().sum::<f32>();
        let mut result = Vec::with_capacity(count as usize);
        let mut start = near;
        for (index, weight) in weights.into_iter().enumerate() {
            let last = index + 1 == count as usize;
            let stop = if last { end } else { start + weight * unit };
            let overlap = light.cascade_transition_fraction * (stop - start);
            let (fade, far) = if last {
                (
                    (stop - end * light.shadow_distance_fadeout_fraction).max(start),
                    stop,
                )
            } else {
                (stop, stop + overlap)
            };
            result.push(Self {
                start,
                end: far,
                fade,
            });
            start = stop;
        }
        result
    }

    /// Enclose asymmetric near and far corners with an axial bounding sphere.
    fn bounds(&self, view: &FSceneView) -> (Vector, f32) {
        let r = view.rect;
        let max_x = (view.center[0] - r.min.x as f32)
            .abs()
            .max((r.max.x as f32 - view.center[0]).abs());
        let max_y = (view.center[1] - r.min.y as f32)
            .abs()
            .max((r.max.y as f32 - view.center[1]).abs());
        let tangent = (max_x / view.focal).hypot(max_y / view.focal_y());
        let center =
            (0.5 * (self.start + self.end) * (1. + tangent * tangent)).clamp(self.start, self.end);
        let radius = |depth: f32| (depth - center).hypot(tangent * depth);
        let position = std::array::from_fn(|i| view.origin[i] + view.forward[i] * center);
        (position, radius(self.start).max(radius(self.end)).max(1.))
    }
}

/// Reserve complete directional cascade chains in the same atlas as finite lights.
pub(super) fn allocate(
    layout: &mut FShadowLayout,
    world: &UWorld,
    view: &FSceneView,
    origin: Vector,
    near: f32,
) -> Result<Vec<FRHIProjectedShadow>, String> {
    let Some(partition) = world.partition.as_ref() else {
        return Ok(Vec::new());
    };
    let mut projections = Vec::new();
    let lights = partition
        .lights
        .iter()
        .filter(|l| !view.hidden(world, l.owner));
    for (index, light) in lights.enumerate() {
        if !light.cast_shadows || light.shadow_amount <= 0. || light.irradiance() == [0.; 3] {
            continue;
        }
        let splits = FSplit::ranges(light, near, view.editor);
        if splits.is_empty() {
            continue;
        }
        let mut size = DEFAULT_TILE;
        let rects = loop {
            if let Some(rects) = layout.place(size, splits.len()) {
                break rects;
            }
            if size == super::MIN_RESOLUTION {
                break Vec::new();
            }
            size /= 2;
        };
        let shadow_view = FDirectionalShadowView::new(world, view, light, origin)
            .map_err(|e| format!("Directional shadow {index}: {e}"))?;
        let count = splits.len() as u32;
        for (split, rect) in splits.iter().zip(rects) {
            let (pivot, scale, span, transform) = shadow_view.projection(view, split, size);
            if transform.as_flattened().iter().any(|v| !v.is_finite()) {
                return Err(format!("Non-finite cascade transform for light {index}"));
            }
            let texel = 1. / (scale * size as f32);
            let distribution = 1. + (texel - 1.) * light.shadow_cascade_bias_distribution;
            let cascade = FRHIShadowCascade {
                split_near: split.start,
                split_far: split.end,
                fade_start: split.fade,
                depth_span: span,
                count,
                bias: 10. * light.shadow_bias * distribution / span,
                slope: 3. * light.shadow_slope_bias,
                sharpen: 1. + 7. * light.shadow_sharpen,
                amount: light.shadow_amount,
            };
            projections.push(FRHIProjectedShadow {
                one_pass_point: false,
                cascade: Some(cascade),
                light: index,
                origin: pivot,
                axes: shadow_view.axes,
                near: 0.,
                scale,
                transform,
                rect,
                draws: Vec::new(),
            });
        }
    }
    Ok(projections)
}
