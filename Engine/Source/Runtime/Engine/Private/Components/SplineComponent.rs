use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform, FVector},
};

#[derive(Clone, Copy, PartialEq)]
enum EInterpCurveMode {
    Constant,
    Linear,
    Cubic,
}

#[derive(Clone)]
struct FInterpCurvePoint<const N: usize> {
    key: f64,
    value: [f64; N],
    arrive: [f64; N],
    leave: [f64; N],
    mode: EInterpCurveMode,
}

#[derive(Clone)]
struct FInterpCurve<const N: usize> {
    points: Vec<FInterpCurvePoint<N>>,
    loop_offset: Option<f64>,
}

#[derive(Clone)]
pub struct FSplineCurves {
    position: FInterpCurve<3>,
    rotation: FInterpCurve<4>,
    scale: FInterpCurve<3>,
    reparam: FInterpCurve<1>,
}

#[derive(Clone)]
pub struct USplineComponent {
    pub curves: FSplineCurves,
    pub transform: FTransform,
}

/// Locate a property while preserving the lifetime of its serialized bytes.
fn field<'a, 'b>(tags: &'b [Tag<'a>], name: &str) -> Result<&'b Tag<'a>, String> {
    tags.iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("Missing spline field {name}"))
}

/// Expand legacy float vectors and LWC coordinates into a common representation.
pub(crate) fn components<const N: usize>(tag: &Tag<'_>) -> Result<[f64; N], String> {
    let mut ar = FArchive::new(tag.data);
    let mut values = [0.; N];
    if tag.data.len() == N * 8 {
        values = ar
            .doubles()
            .map_err(|e| format!("{} doubles: {e}", tag.name))?;
    } else if tag.data.len() == N * 4 {
        for value in &mut values {
            let bits = ar
                .i32(&tag.name)
                .map_err(|e| format!("{} scalar: {e}", tag.name))?;
            *value = f64::from(f32::from_bits(bits as u32));
        }
    } else {
        return Err(format!("Unexpected {} size {}", tag.name, tag.data.len()));
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(format!("Nonfinite {}", tag.name));
    }
    Ok(values)
}

/// Evaluate a Hermite segment and its derivative with respect to normalized time.
pub(crate) fn hermite<const N: usize>(
    p: [f64; N],
    a: [f64; N],
    q: [f64; N],
    b: [f64; N],
    t: f64,
) -> ([f64; N], [f64; N]) {
    let quadratic: [f64; N] = std::array::from_fn(|i| 3. * (q[i] - p[i]) - 2. * a[i] - b[i]);
    let cubic: [f64; N] = std::array::from_fn(|i| 2. * (p[i] - q[i]) + a[i] + b[i]);
    (
        std::array::from_fn(|i| p[i] + t * (a[i] + t * (quadratic[i] + t * cubic[i]))),
        std::array::from_fn(|i| a[i] + t * (2. * quadratic[i] + 3. * t * cubic[i])),
    )
}

/// Normalize an axis without injecting a direction into a degenerate segment.
pub(crate) fn unit(v: FVector) -> FVector {
    let sq = v.iter().map(|x| x * x).sum::<f64>();
    if sq < 1e-8 {
        [0.; 3]
    } else {
        v.map(|x| x / sq.sqrt())
    }
}

/// Form the remaining perpendicular axis of a spline frame.
pub(crate) fn cross(a: FVector, b: FVector) -> FVector {
    std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        a[j] * b[k] - a[k] * b[j]
    })
}

impl<const N: usize> FInterpCurvePoint<N> {
    /// Decode a reflected interpolation point and its explicit tangent mode.
    fn read(pkg: &FPackage, tags: &[Tag<'_>]) -> Result<Self, String> {
        let scalar = field(tags, "InVal").map_err(|e| format!("Input: {e}"))?;
        let [key] = components(scalar).map_err(|e| format!("Curve input: {e}"))?;
        let vector = |key: &str| -> Result<[f64; N], String> {
            let t = field(tags, key).map_err(|e| format!("Point: {e}"))?;
            components(t).map_err(|e| format!("Curve value: {e}"))
        };
        let mode = field(tags, "InterpMode").map_err(|e| format!("Interpolation: {e}"))?;
        let name = pkg
            .names
            .resolve(&mut FArchive::new(mode.data))
            .map_err(|e| format!("Point mode: {e}"))?;
        let mode = match name.rsplit("::").next() {
            Some("CIM_Linear") => EInterpCurveMode::Linear,
            Some("CIM_Constant") => EInterpCurveMode::Constant,
            Some("CIM_CurveAuto" | "CIM_CurveAutoClamped" | "CIM_CurveUser" | "CIM_CurveBreak") => {
                EInterpCurveMode::Cubic
            }
            _ => return Err(format!("Invalid interpolation mode {name}")),
        };
        Ok(Self {
            key,
            mode,
            value: vector("OutVal").map_err(|e| format!("Output: {e}"))?,
            arrive: vector("ArriveTangent").map_err(|e| format!("Incoming: {e}"))?,
            leave: vector("LeaveTangent").map_err(|e| format!("Outgoing: {e}"))?,
        })
    }
}

impl<const N: usize> FInterpCurve<N> {
    /// Read the curve table and reject unsorted times before binary search.
    fn read(pkg: &FPackage, tags: &[Tag<'_>], key: &str, ty: &str) -> Result<Self, String> {
        let curve = field(tags, key).map_err(|e| format!("Curve: {e}"))?;
        let version = pkg.summary.property_version();
        let properties = Tag::fields(&mut FArchive::new(curve.data), &pkg.names, version)
            .map_err(|e| format!("Curve {key}: {e}"))?;
        let rows = field(&properties, "Points")
            .map_err(|e| format!("Curve {key}: {e}"))?
            .structures(&pkg.names, version, ty)
            .map_err(|e| format!("Points {key}: {e}"))?;
        let mut points = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            points.push(FInterpCurvePoint::read(pkg, row).map_err(|e| format!("{key}[{i}]: {e}"))?)
        }
        if points.is_empty() || points.windows(2).any(|w| w[1].key < w[0].key) {
            return Err(format!("Invalid point times on {key}"));
        }
        let loop_offset = if properties
            .iter()
            .any(|t| t.name == "bIsLooped" && t.flags & 16 != 0)
        {
            let t = field(&properties, "LoopKeyOffset").map_err(|e| format!("Cycle: {e}"))?;
            let [offset] = components(t).map_err(|e| format!("Loop interval: {e}"))?;
            if offset <= 0. {
                return Err(format!("Invalid loop period on {key}"));
            }
            Some(offset)
        } else {
            None
        };
        Ok(Self {
            points,
            loop_offset,
        })
    }

    /// Return adjacent knots, key spacing and normalized time, including a closing segment.
    fn segment(&self, key: f64) -> (&FInterpCurvePoint<N>, &FInterpCurvePoint<N>, f64, f64) {
        let i = self.points.partition_point(|p| p.key <= key);
        let a = &self.points[i.saturating_sub(1)];
        if i == 0 {
            return (a, a, 0., 0.);
        }
        let (b, dt) = if let Some(b) = self.points.get(i) {
            (b, b.key - a.key)
        } else if let Some(dt) = self.loop_offset {
            (&self.points[0], dt)
        } else {
            return (a, a, 0., 0.);
        };
        (a, b, dt, ((key - a.key) / dt).clamp(0., 1.))
    }

    /// Interpolate values and return the derivative in input-key units.
    fn evaluate(&self, key: f64) -> ([f64; N], [f64; N]) {
        let (a, b, dt, t) = self.segment(key);
        if dt <= 0. {
            return (a.value, if key < a.key { a.leave } else { a.arrive });
        }
        match a.mode {
            EInterpCurveMode::Constant => (a.value, [0.; N]),
            EInterpCurveMode::Linear => {
                let diff: [f64; N] = std::array::from_fn(|i| b.value[i] - a.value[i]);
                (
                    std::array::from_fn(|i| a.value[i] + t * diff[i]),
                    diff.map(|x| x / dt),
                )
            }
            EInterpCurveMode::Cubic => {
                let (p, d) = hermite(
                    a.value,
                    a.leave.map(|x| x * dt),
                    b.value,
                    b.arrive.map(|x| x * dt),
                    t,
                );
                (p, d.map(|x| x / dt))
            }
        }
    }
}

/// Interpolate unit quaternions with optional shortest-path sign correction.
fn slerp(a: [f64; 4], b: [f64; 4], t: f64, shortest: bool) -> [f64; 4] {
    let dot = a
        .iter()
        .zip(b)
        .map(|(x, y)| x * y)
        .sum::<f64>()
        .clamp(-1., 1.);
    let sign = if shortest && dot < 0. { -1. } else { 1. };
    let angle = (dot * sign).acos();
    let weights = if angle.sin().abs() < 1e-6 {
        [1. - t, t]
    } else {
        [
            ((1. - t) * angle).sin() / angle.sin(),
            (t * angle).sin() / angle.sin(),
        ]
    };
    let q: [f64; 4] = std::array::from_fn(|i| a[i] * weights[0] + b[i] * weights[1] * sign);
    let length = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    if length < 1e-8 {
        a
    } else {
        q.map(|x| x / length)
    }
}

impl FSplineCurves {
    /// Bind the three synchronized tracks and the serialized distance-to-key table.
    pub fn read(pkg: &FPackage, tag: &Tag<'_>) -> Result<Self, String> {
        let fields = Tag::fields(
            &mut FArchive::new(tag.data),
            &pkg.names,
            pkg.summary.property_version(),
        )
        .map_err(|e| format!("Spline data: {e}"))?;
        let position = FInterpCurve::read(pkg, &fields, "Position", "InterpCurvePointVector")
            .map_err(|e| format!("Position: {e}"))?;
        let scale = FInterpCurve::read(pkg, &fields, "Scale", "InterpCurvePointVector")
            .map_err(|e| format!("Scale: {e}"))?;
        let rotation = FInterpCurve::read(pkg, &fields, "Rotation", "InterpCurvePointQuat")
            .map_err(|e| format!("Rotation: {e}"))?;
        let reparam = FInterpCurve::read(pkg, &fields, "ReparamTable", "InterpCurvePointFloat")
            .map_err(|e| format!("Distance: {e}"))?;
        if position.points.len() != scale.points.len()
            || position.points.len() != rotation.points.len()
        {
            return Err("Inconsistent spline tracks".into());
        }
        Ok(Self {
            position,
            rotation,
            scale,
            reparam,
        })
    }

    /// Return the authored number of control points.
    pub fn point_count(&self) -> usize {
        self.position.points.len()
    }

    /// Return the distance at the last reparameterization sample.
    pub fn length(&self) -> f64 {
        self.reparam.points[self.reparam.points.len() - 1].key
    }

    /// Convert a clamped distance into the original interpolation key.
    pub fn input_key(&self, distance: f64) -> f64 {
        self.reparam.evaluate(distance).0[0]
    }

    /// Rotate the reference up vector with the authored quaternion track.
    fn orientation(&self, key: f64) -> FQuat {
        let (a, b, dt, t) = self.rotation.segment(key);
        if dt <= 0. || a.mode == EInterpCurveMode::Constant {
            return FQuat(a.value);
        }
        let q = slerp(a.value, b.value, t, true);
        if a.mode == EInterpCurveMode::Linear {
            return FQuat(q);
        }
        FQuat(slerp(
            q,
            slerp(a.leave, b.arrive, t, false),
            2. * t * (1. - t),
            false,
        ))
    }

    /// Construct a local transform with X along the tangent and Z constrained by the up track.
    pub fn transform_at_key(&self, key: f64) -> Result<FTransform, String> {
        if !key.is_finite() {
            return Err("Nonfinite input key".into());
        }
        let (translation, tangent) = self.position.evaluate(key);
        let x = unit(tangent);
        let up = self.orientation(key).rotate([0., 0., 1.]);
        let mut y = unit(cross(up, x));
        if y == [0.; 3] {
            y = unit(cross(
                if x[2].abs() < 0.999 {
                    [0., 0., 1.]
                } else {
                    [1., 0., 0.]
                },
                x,
            ))
        }
        let [a, b, c] = [x, y, cross(x, y)].map(|[x, y, z]| [x, y, z, 0.]);
        let mut pose = FQuat::instance_transform([a, b, c, [0., 0., 0., 1.]])
            .map_err(|e| format!("Spline frame: {e}"))?;
        pose.translation = translation;
        pose.scale = self.scale.evaluate(key).0;
        Ok(pose)
    }
}

impl<const N: usize> FInterpCurvePoint<N> {
    /// Build an indexed knot with zero tangents before automatic tangent generation.
    fn indexed(index: usize, value: [f64; N], mode: EInterpCurveMode) -> Self {
        Self {
            key: index as f64,
            value,
            mode,
            arrive: [0.; N],
            leave: [0.; N],
        }
    }
}

impl<const N: usize> FInterpCurve<N> {
    /// Initialize the synchronized default tracks on a runtime-created open spline.
    fn repeated(count: usize, value: [f64; N]) -> Self {
        Self {
            points: (0..count)
                .map(|i| FInterpCurvePoint::indexed(i, value, EInterpCurveMode::Linear))
                .collect(),
            loop_offset: None,
        }
    }
}

impl FSplineCurves {
    /// Integrate the scaled Hermite derivative using fifth-order Gauss-Legendre quadrature.
    fn arc(&self, i: usize, fraction: f64, scale: FVector) -> f64 {
        let a = &self.position.points[i];
        let b = &self.position.points[i + 1];
        let speed = |t: f64| {
            let (_, d) = hermite(a.value, a.leave, b.value, b.arrive, t);
            d.iter()
                .zip(scale)
                .map(|(x, s)| (x * s).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        let half = fraction * 0.5;
        let pair = |offset: f64| speed(half * (1. - offset)) + speed(half * (1. + offset));
        half * (speed(half) * (128. / 225.)
            + pair(0.5384693101056831) * 0.4786286704993665
            + pair(0.906179845938664) * 0.2369268850561891)
    }

    /// Recompute open auto tangents and the distance table after a scripted point edit.
    fn refresh(&mut self, scale: FVector, steps: usize) -> Result<(), String> {
        let count = self.position.points.len();
        if count < 2 || steps == 0 || self.position.loop_offset.is_some() {
            return Err("Expected an open curve with at least two points".into());
        }
        for i in 0..count {
            let prev = &self.position.points[i.saturating_sub(1)];
            let next = &self.position.points[(i + 1).min(count - 1)];
            let tangent =
                std::array::from_fn(|j| (next.value[j] - prev.value[j]) / (next.key - prev.key));
            let point = &mut self.position.points[i];
            point.arrive = tangent;
            point.leave = tangent;
        }
        let mut table = std::mem::take(&mut self.reparam.points);
        table.clear();
        let mut distance = 0.;
        for i in 0..count - 1 {
            for j in 0..steps {
                let t = j as f64 / steps as f64;
                let key = if j == 0 {
                    distance
                } else {
                    distance + self.arc(i, t, scale)
                };
                table.push(FInterpCurvePoint {
                    key,
                    value: [i as f64 + t],
                    arrive: [0.],
                    leave: [0.],
                    mode: EInterpCurveMode::Linear,
                });
            }
            distance += self.arc(i, 1., scale);
        }
        if !distance.is_finite() {
            return Err("Nonfinite spline length".into());
        }
        table.push(FInterpCurvePoint {
            key: distance,
            value: [(count - 1) as f64],
            arrive: [0.],
            leave: [0.],
            mode: EInterpCurveMode::Linear,
        });
        self.reparam.points = table;
        Ok(())
    }
}

impl USplineComponent {
    /// Construct a new open component using the native default position, rotation and scale tracks.
    pub(crate) fn from_points(transform: FTransform, points: &[FVector]) -> Result<Self, String> {
        if !(2..=65536).contains(&points.len())
            || !points.as_flattened().iter().all(|x| x.is_finite())
        {
            return Err("Invalid spline control points".into());
        }
        let position = FInterpCurve {
            points: points
                .iter()
                .enumerate()
                .map(|(i, p)| FInterpCurvePoint::indexed(i, *p, EInterpCurveMode::Cubic))
                .collect(),
            loop_offset: None,
        };
        let mut curves = FSplineCurves {
            position,
            rotation: FInterpCurve::repeated(points.len(), [0., 0., 0., 1.]),
            scale: FInterpCurve::repeated(points.len(), [1.; 3]),
            reparam: FInterpCurve::repeated(0, [0.]),
        };
        curves
            .refresh(transform.scale, 10)
            .map_err(|e| format!("Initialize curve: {e}"))?;
        Ok(Self { transform, curves })
    }

    /// Change one runtime knot, optionally deferring distance table reconstruction.
    pub(crate) fn move_point(
        &mut self,
        index: usize,
        local: FVector,
        update: bool,
    ) -> Result<(), String> {
        if !local.iter().all(|v| v.is_finite()) {
            return Err("Invalid spline location".into());
        }
        self.curves
            .position
            .points
            .get_mut(index)
            .ok_or_else(|| format!("No spline knot {index}"))?
            .value = local;
        if update {
            self.rebuild()
                .map_err(|e| format!("Move knot {index}: {e}"))?
        }
        Ok(())
    }

    /// Synchronize automatic tangents and the lookup table for a runtime spline.
    pub(crate) fn rebuild(&mut self) -> Result<(), String> {
        self.curves
            .refresh(self.transform.scale, 10)
            .map_err(|e| format!("Update spline: {e}"))
    }

    /// Evaluate the spline at a distance in either component or world space.
    pub fn transform_at_distance(&self, distance: f64, world: bool) -> Result<FTransform, String> {
        if !distance.is_finite() {
            return Err("Nonfinite distance".into());
        }
        let local = self
            .curves
            .transform_at_key(self.curves.input_key(distance))
            .map_err(|e| format!("Spline sample: {e}"))?;
        Ok(if world {
            self.transform.child(local, [false; 3])
        } else {
            local
        })
    }
}
