use ue_core::transform::FTransform;

/// Transform a direction and distance into a world-space line endpoint.
fn endpoint(pose: FTransform, point: [f64; 3]) -> [f32; 3] {
    let rotated = pose.rotation.rotate(point);
    std::array::from_fn(|i| (pose.translation[i] + rotated[i]) as f32)
}

/// Tessellate the three principal great circles at the editor's radius-dependent resolution.
pub fn wire_sphere_auto_sides(
    pose: FTransform,
    radius: f64,
    mut line: impl FnMut([f32; 3], [f32; 3]),
) {
    let count = ((radius / 4.) as usize).clamp(16, 64);
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let point = |n: usize| {
            let (sin, cos) = (std::f64::consts::TAU * n as f64 / count as f64).sin_cos();
            let mut v = [0.; 3];
            v[i] = radius * cos * pose.scale[i];
            v[j] = radius * sin * pose.scale[j];
            endpoint(pose, v)
        };
        let mut prev = point(0);
        for n in 1..=count {
            let next = point(n);
            line(prev, next);
            prev = next;
        }
    }
}

/// Emit the spot visualizer's rim, radial edges and two orthogonal spherical cap arcs.
pub fn sphere_capped_cone(
    pose: FTransform,
    radius: f64,
    degrees: f32,
    mut line: impl FnMut([f32; 3], [f32; 3]),
) {
    let angle = f64::from(degrees).to_radians();
    let half = angle.clamp(0.001, 89f64.to_radians() + 0.001);
    let origin = pose.translation.map(|x| x as f32);
    let point = |a: f64, b: f64| {
        let (s, c) = a.sin_cos();
        let (z, y) = b.sin_cos();
        endpoint(pose, [radius * c, radius * s * y, radius * s * z])
    };
    let step = std::f64::consts::TAU / 32.;
    let mut prev = point(half, 0.);
    for n in 1..=32 {
        let next = point(half, n as f64 * step);
        line(origin, next);
        line(prev, next);
        prev = next;
    }
    for axis in [0., std::f64::consts::FRAC_PI_2] {
        let mut prev = point(-angle, axis);
        for n in 1..=10 {
            let next = point(angle * (n as f64 / 5. - 1.), axis);
            line(prev, next);
            prev = next;
        }
    }
}
