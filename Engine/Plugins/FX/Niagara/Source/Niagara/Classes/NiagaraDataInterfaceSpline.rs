use crate::vector_vm::{FVectorVMExternalFunctionContext, FVectorVMExternalRegister};
use ue_core::transform::{FQuat, FTransform, FVector};

/// Resolves which spline component supplies runtime spline data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENDISplineSourceMode {
    #[default]
    Default,
    AttachParentOnly,
    ParameterBindingOnly,
}

/// Selects local spline space versus component world space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESplineCoordinateSpace {
    #[default]
    Local,
    World,
}

/// Curve key tangent interpolation mode matching `EInterpCurveMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EInterpCurveMode {
    #[default]
    Linear,
    CurveAuto,
    Constant,
    CurveUser,
    CurveBreak,
    CurveAutoClamped,
}

/// Identifies which directional basis vector a spline sample call evaluates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ESplineSampleVectorKind {
    Up,
    Right,
    Direction,
    Tangent,
}

/// Control key on a 3D spline position or scale curve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FInterpCurvePointVector {
    pub in_val: f32,
    pub out_val: FVector,
    pub arrive_tangent: FVector,
    pub leave_tangent: FVector,
    pub interp_mode: EInterpCurveMode,
}

/// Cubic Hermite curve for 3D vectors (`Position`, `Scale`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FInterpCurveVector {
    pub points: Vec<FInterpCurvePointVector>,
    pub b_is_looped: bool,
    pub loop_key_offset: f32,
}

impl FInterpCurveVector {
    /// Evaluate cubic Hermite position or first derivative at `t`.
    fn eval_segment(&self, t: f32, default: FVector, derivative: bool) -> FVector {
        let count = self.points.len();
        if count == 0 {
            return default;
        }
        if count < 2 {
            return if derivative {
                self.points[0].leave_tangent
            } else {
                self.points[0].out_val
            };
        }
        if !derivative && t <= self.points[0].in_val {
            return self.points[0].out_val;
        }
        if !derivative && t >= self.points[count - 1].in_val {
            return self.points[count - 1].out_val;
        }
        let clamped = t.clamp(self.points[0].in_val, self.points[count - 1].in_val);
        let idx = find_segment(&self.points, clamped, |p| p.in_val);
        let (p0, p1) = (&self.points[idx], &self.points[idx + 1]);
        let diff = (p1.in_val - p0.in_val) as f64;
        if diff <= 0.0 {
            return if derivative { default } else { p0.out_val };
        }
        if p0.interp_mode == EInterpCurveMode::Constant {
            return if derivative { [0.0; 3] } else { p0.out_val };
        }
        let a = ((clamped - p0.in_val) as f64 / diff).clamp(0.0, 1.0);
        if p0.interp_mode == EInterpCurveMode::Linear {
            return std::array::from_fn(|i| {
                if derivative {
                    (p1.out_val[i] - p0.out_val[i]) / diff
                } else {
                    p0.out_val[i] + (p1.out_val[i] - p0.out_val[i]) * a
                }
            });
        }
        let a2 = a * a;
        let (w0, w1, w2, w3) = if derivative {
            (
                6.0 * a2 - 6.0 * a,
                3.0 * a2 - 4.0 * a + 1.0,
                -6.0 * a2 + 6.0 * a,
                3.0 * a2 - 2.0 * a,
            )
        } else {
            let a3 = a2 * a;
            (
                2.0 * a3 - 3.0 * a2 + 1.0,
                a3 - 2.0 * a2 + a,
                -2.0 * a3 + 3.0 * a2,
                a3 - a2,
            )
        };
        let scale = if derivative { 1.0 / diff } else { 1.0 };
        std::array::from_fn(|i| {
            (w0 * p0.out_val[i]
                + w1 * (p0.leave_tangent[i] * diff)
                + w2 * p1.out_val[i]
                + w3 * (p1.arrive_tangent[i] * diff))
                * scale
        })
    }

    /// Evaluate the vector curve at `in_val`, matching `FInterpCurve<FVector>::Eval`.
    pub fn eval(&self, in_val: f32, default: FVector) -> FVector {
        self.eval_segment(in_val, default, false)
    }

    /// Evaluate the first derivative at `in_val`, matching `EvalDerivative`.
    pub fn eval_derivative(&self, in_val: f32, default: FVector) -> FVector {
        self.eval_segment(in_val, default, true)
    }

    /// Find the spline input key closest to `point_in_space`, returning `(key, dist_sq)`.
    pub fn find_nearest(&self, point_in_space: FVector) -> (f32, f64) {
        let count = self.points.len();
        if count == 0 {
            return (0.0, 0.0);
        }
        if count == 1 {
            return (
                self.points[0].in_val,
                dist_sq(point_in_space, self.points[0].out_val),
            );
        }
        let mut best = (self.points[0].in_val, f64::MAX);
        for seg in 0..(count - 1) {
            let candidate = self.find_nearest_in_segment(
                self.points[seg].in_val,
                self.points[seg + 1].in_val,
                point_in_space,
            );
            if candidate.1 < best.1 {
                best = candidate;
            }
        }
        best
    }

    /// Subdivide and refine one spline segment to locate the closest point.
    fn find_nearest_in_segment(&self, t0: f32, t1: f32, target: FVector) -> (f32, f64) {
        let mut best = (t0, dist_sq(target, self.eval(t0, [0.0; 3])));
        for step in 1..=16 {
            let t = t0 + (t1 - t0) * (step as f32 / 16.0);
            let d = dist_sq(target, self.eval(t, [0.0; 3]));
            if d < best.1 {
                best = (t, d);
            }
        }
        let mut span = (t1 - t0) / 16.0;
        for _ in 0..8 {
            span *= 0.5;
            for cand in [(best.0 - span).max(t0), (best.0 + span).min(t1)] {
                let d = dist_sq(target, self.eval(cand, [0.0; 3]));
                if d < best.1 {
                    best = (cand, d);
                }
            }
        }
        best
    }
}

/// Quaternion key on a spline rotation track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FInterpCurvePointQuat {
    pub in_val: f32,
    pub out_val: FQuat,
    pub interp_mode: EInterpCurveMode,
}

/// Quaternion spline rotation track (`FSplineCurves::Rotation`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FInterpCurveQuat {
    pub points: Vec<FInterpCurvePointQuat>,
}

/// Resolve clamped segment index and normalized interpolation factor for linear/slerp tracks.
fn linear_segment_param<T>(points: &[T], in_val: f32, key_of: fn(&T) -> f32) -> (usize, f32) {
    let idx = find_segment(points, in_val, key_of);
    let (k0, k1) = (key_of(&points[idx]), key_of(&points[idx + 1]));
    let diff = k1 - k0;
    let alpha = if diff > 0.0 {
        ((in_val - k0) / diff).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (idx, alpha)
}

impl FInterpCurveQuat {
    /// Evaluate normalized quaternion at `in_val` via shortest-path slerp.
    pub fn eval(&self, in_val: f32, default: FQuat) -> FQuat {
        match self.points.as_slice() {
            [] => default,
            [p] => normalize_quat(p.out_val),
            pts if in_val <= pts[0].in_val => normalize_quat(pts[0].out_val),
            pts if in_val >= pts[pts.len() - 1].in_val => {
                normalize_quat(pts[pts.len() - 1].out_val)
            }
            pts => {
                let (idx, a) = linear_segment_param(pts, in_val, |p| p.in_val);
                let (p0, p1) = (&pts[idx], &pts[idx + 1]);
                if p0.interp_mode == EInterpCurveMode::Constant {
                    normalize_quat(p0.out_val)
                } else {
                    normalize_quat(p0.out_val.slerp(p1.out_val, a as f64))
                }
            }
        }
    }
}

/// Scalar reparameterization sample mapping distance to spline key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FInterpCurvePointFloat {
    pub in_val: f32,
    pub out_val: f32,
}

/// Linear distance-to-key lookup curve (`FSplineCurves::ReparamTable`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FInterpCurveFloat {
    pub points: Vec<FInterpCurvePointFloat>,
}

impl FInterpCurveFloat {
    /// Evaluate interpolated float value at `in_val`.
    pub fn eval(&self, in_val: f32, default: f32) -> f32 {
        match self.points.as_slice() {
            [] => default,
            [p] => p.out_val,
            pts if in_val <= pts[0].in_val => pts[0].out_val,
            pts if in_val >= pts[pts.len() - 1].in_val => pts[pts.len() - 1].out_val,
            pts => {
                let (idx, a) = linear_segment_param(pts, in_val, |p| p.in_val);
                pts[idx].out_val + (pts[idx + 1].out_val - pts[idx].out_val) * a
            }
        }
    }
}

/// Position, rotation, scale, and arc-length reparameterization curves of a spline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSplineCurves {
    pub position: FInterpCurveVector,
    pub rotation: FInterpCurveQuat,
    pub scale: FInterpCurveVector,
    pub reparam_table: FInterpCurveFloat,
    pub version: u32,
}

impl FSplineCurves {
    /// Rebuild `reparam_table` by integrating segment arc lengths at `steps_per_segment`.
    pub fn update_spline(&mut self, steps_per_segment: i32) {
        self.reparam_table.points.clear();
        let num_points = self.position.points.len();
        if num_points == 0 {
            return;
        }
        let steps = steps_per_segment.max(1);
        let mut total_len = 0.0f32;
        self.reparam_table.points.push(FInterpCurvePointFloat {
            in_val: 0.0,
            out_val: self.position.points[0].in_val,
        });
        for seg in 0..(num_points - 1) {
            let (k0, k1) = (
                self.position.points[seg].in_val,
                self.position.points[seg + 1].in_val,
            );
            let mut prev = self.position.points[seg].out_val;
            for step in 1..=steps {
                let key = k0 + (k1 - k0) * (step as f32 / steps as f32);
                let pos = self.position.eval(key, [0.0; 3]);
                total_len += dist_sq(prev, pos).sqrt() as f32;
                self.reparam_table.points.push(FInterpCurvePointFloat {
                    in_val: total_len,
                    out_val: key,
                });
                prev = pos;
            }
        }
        self.version = self.version.wrapping_add(1);
    }

    /// Return total integrated spline arc length matching `FSplineCurves::GetSplineLength`.
    pub fn get_spline_length(&self) -> f32 {
        self.reparam_table.points.last().map_or(0.0, |p| p.in_val)
    }
}

/// Uniform-distance LUT cache mirroring `FNiagaraDataInterfaceSplineLUT`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraDataInterfaceSplineLUT {
    pub positions: Vec<FVector>,
    pub scales: Vec<FVector>,
    pub rotations: Vec<FQuat>,
    pub spline_length: f32,
    pub spline_distance_step: f32,
    pub inv_spline_distance_step: f32,
    pub max_index: i32,
}

impl Default for FNiagaraDataInterfaceSplineLUT {
    /// Construct an empty, unbuilt spline LUT.
    fn default() -> Self {
        Self {
            positions: Vec::new(),
            scales: Vec::new(),
            rotations: Vec::new(),
            spline_length: 0.0,
            spline_distance_step: 0.0,
            inv_spline_distance_step: 0.0,
            max_index: -1,
        }
    }
}

impl FNiagaraDataInterfaceSplineLUT {
    /// Sample uniform-distance LUT entries across `spline_curves`.
    pub fn build_lut(&mut self, spline_curves: &FSplineCurves, num_steps: i32) {
        let num_steps = num_steps.max(0);
        self.reset();
        self.max_index = num_steps - 1;
        self.spline_length = spline_curves.get_spline_length();
        self.spline_distance_step = if self.max_index > 0 {
            self.spline_length / self.max_index as f32
        } else {
            0.0
        };
        self.inv_spline_distance_step = if self.spline_distance_step > 0.0 {
            1.0 / self.spline_distance_step
        } else {
            0.0
        };
        for index in 0..num_steps {
            let key = spline_curves
                .reparam_table
                .eval(index as f32 * self.spline_distance_step, 0.0);
            self.positions
                .push(spline_curves.position.eval(key, [0.0; 3]));
            self.scales.push(spline_curves.scale.eval(key, [1.0; 3]));
            self.rotations.push(
                spline_curves
                    .rotation
                    .eval(key, FQuat([0.0, 0.0, 0.0, 1.0])),
            );
        }
    }

    /// Clear all cached LUT tables and distance metadata.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Map `in_distance` to surrounding LUT indices `(prev_key, next_key, alpha)`.
    pub fn find_neighbor_keys(&self, in_distance: f32) -> (i32, i32, f32) {
        if self.max_index < 0 {
            return (-1, -1, 0.0);
        }
        let key = in_distance * self.inv_spline_distance_step;
        (
            (key.floor() as i32).clamp(0, self.max_index),
            (key.ceil() as i32).clamp(0, self.max_index),
            key.fract(),
        )
    }
}

/// Per-instance cached spline geometry and transforms matching `FNDISpline_InstanceData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNDISplineInstanceData {
    pub b_valid: bool,
    pub spline_curves: FSplineCurves,
    pub spline_lut: FNiagaraDataInterfaceSplineLUT,
    pub transform: [[f32; 4]; 4],
    pub transform_inverse_transposed: [[f32; 4]; 4],
    pub transform_quat: FQuat,
    pub component_transform: FTransform,
    pub default_up_vector: FVector,
}

impl Default for FNDISplineInstanceData {
    /// Initialize identity spline instance data.
    fn default() -> Self {
        let id = transform_to_matrix(FTransform::identity());
        Self {
            b_valid: false,
            spline_curves: FSplineCurves::default(),
            spline_lut: FNiagaraDataInterfaceSplineLUT::default(),
            transform: id,
            transform_inverse_transposed: id,
            transform_quat: FQuat([0.0, 0.0, 0.0, 1.0]),
            component_transform: FTransform::identity(),
            default_up_vector: [0.0, 0.0, 1.0],
        }
    }
}

impl FNDISplineInstanceData {
    /// Populate curves, transforms, and optional LUT from a spline definition.
    pub fn set_spline(
        &mut self,
        curves: FSplineCurves,
        component_transform: FTransform,
        use_lut: bool,
        num_lut_steps: i32,
    ) {
        self.b_valid = true;
        self.spline_curves = curves;
        self.component_transform = component_transform;
        self.transform_quat = component_transform.rotation;
        self.transform = transform_to_matrix(component_transform);
        let inv = transform_to_matrix(component_transform.inverse());
        self.transform_inverse_transposed =
            std::array::from_fn(|r| std::array::from_fn(|c| inv[c][r]));
        if use_lut {
            self.spline_lut
                .build_lut(&self.spline_curves, num_lut_steps);
        } else {
            self.spline_lut.reset();
        }
    }

    /// Return total arc length matching `GetSplineLength<UseLUT>`.
    pub fn get_spline_length(&self, use_lut: bool) -> f32 {
        if use_lut {
            self.spline_lut.spline_length
        } else {
            self.spline_curves.get_spline_length()
        }
    }

    /// Convert distance along spline to parameter key (passthrough when LUT enabled).
    pub fn convert_distance_to_key(&self, in_distance: f32, use_lut: bool) -> f32 {
        if use_lut {
            in_distance
        } else {
            self.spline_curves.reparam_table.eval(in_distance, 0.0)
        }
    }

    /// Evaluate spline local position using LUT interpolation or analytical Hermite curves.
    pub fn evaluate_position(&self, in_key: f32, use_lut: bool) -> FVector {
        if !use_lut {
            return self.spline_curves.position.eval(in_key, [0.0; 3]);
        }
        match self.spline_lut.find_neighbor_keys(in_key) {
            (p, _, _) if p < 0 => [0.0; 3],
            (p, n, a) if p != n => std::array::from_fn(|i| {
                self.spline_lut.positions[p as usize][i]
                    + (self.spline_lut.positions[n as usize][i]
                        - self.spline_lut.positions[p as usize][i])
                        * a as f64
            }),
            (p, _, _) => self.spline_lut.positions[p as usize],
        }
    }

    /// Evaluate spline local rotation using LUT slerp or curve track evaluation.
    pub fn evaluate_rotation(&self, in_key: f32, use_lut: bool) -> FQuat {
        if !use_lut {
            return self
                .spline_curves
                .rotation
                .eval(in_key, FQuat([0.0, 0.0, 0.0, 1.0]));
        }
        match self.spline_lut.find_neighbor_keys(in_key) {
            (p, _, _) if p < 0 => FQuat([0.0, 0.0, 0.0, 1.0]),
            (p, n, a) if p != n => self.spline_lut.rotations[p as usize]
                .slerp(self.spline_lut.rotations[n as usize], a as f64),
            (p, _, _) => self.spline_lut.rotations[p as usize],
        }
    }

    /// Evaluate local position derivative using LUT neighbor delta or curve derivative.
    pub fn evaluate_derivative_position(&self, in_key: f32, use_lut: bool) -> FVector {
        if !use_lut {
            return self
                .spline_curves
                .position
                .eval_derivative(in_key, [0.0; 3]);
        }
        let (mut p, mut n, _) = self.spline_lut.find_neighbor_keys(in_key);
        if p < 0 {
            return [0.0; 3];
        }
        if p == n {
            if n < self.spline_lut.max_index {
                n += 1;
            } else if p > 0 {
                p -= 1;
            } else {
                return [0.0; 3];
            }
        }
        let (a, b) = (
            self.spline_lut.positions[p as usize],
            self.spline_lut.positions[n as usize],
        );
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
    }

    /// Dispatch any directional vector sample kind at `distance`.
    pub fn get_vector_kind_at_distance(
        &self,
        kind: ESplineSampleVectorKind,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FVector {
        match kind {
            ESplineSampleVectorKind::Up => self.get_up_vector_at_distance_along_spline(d, sp, lut),
            ESplineSampleVectorKind::Right => {
                self.get_right_vector_at_distance_along_spline(d, sp, lut)
            }
            ESplineSampleVectorKind::Direction => {
                self.get_direction_at_distance_along_spline(d, sp, lut)
            }
            ESplineSampleVectorKind::Tangent => {
                self.get_tangent_at_distance_along_spline(d, sp, lut)
            }
        }
    }

    /// Find nearest parameter key or normalized LUT index matching `EvaluateFindNearestPosition`.
    pub fn evaluate_find_nearest_position(&self, local_pos: FVector, use_lut: bool) -> f32 {
        if !use_lut {
            return self.spline_curves.position.find_nearest(local_pos).0;
        }
        let idx = self
            .spline_lut
            .positions
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| dist_sq(local_pos, **a).total_cmp(&dist_sq(local_pos, **b)))
            .map_or(0, |(i, _)| i);
        let last = self.spline_lut.positions.len().saturating_sub(1);
        if idx > 0 && last > 0 {
            idx as f32 / last as f32
        } else {
            0.0
        }
    }

    /// Sample spline location at `distance` in local or world coordinate space.
    pub fn get_location_at_distance_along_spline(
        &self,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FVector {
        let loc = self.evaluate_position(self.convert_distance_to_key(d, lut), lut);
        if sp == ESplineCoordinateSpace::World {
            self.component_transform.position(loc)
        } else {
            loc
        }
    }

    /// Sample spline orientation quaternion at `distance` matching `FNDISpline_InstanceData`.
    pub fn get_quaternion_at_distance_along_spline(
        &self,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FQuat {
        let key = self.convert_distance_to_key(d, lut);
        let rot = quat_from_xz(
            safe_normal(self.evaluate_position(key, lut)),
            self.evaluate_rotation(key, lut)
                .rotate(self.default_up_vector),
        );
        if sp == ESplineCoordinateSpace::World {
            self.component_transform.rotation.compose(rot)
        } else {
            rot
        }
    }

    /// Sample local or world basis axis at `distance` using spline rotation.
    fn sample_basis_axis(
        &self,
        d: f32,
        axis: FVector,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FVector {
        let v = self
            .get_quaternion_at_distance_along_spline(d, ESplineCoordinateSpace::Local, lut)
            .rotate(axis);
        if sp == ESplineCoordinateSpace::World {
            safe_normal(self.component_transform.rotation.rotate(v))
        } else {
            v
        }
    }

    /// Sample local or world spline up vector at `distance`.
    pub fn get_up_vector_at_distance_along_spline(
        &self,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FVector {
        self.sample_basis_axis(d, [0.0, 0.0, 1.0], sp, lut)
    }

    /// Sample local or world spline right vector at `distance`.
    pub fn get_right_vector_at_distance_along_spline(
        &self,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FVector {
        self.sample_basis_axis(d, [0.0, 1.0, 0.0], sp, lut)
    }

    /// Sample spline tangent or normalized direction at `distance`.
    fn sample_tangent_impl(
        &self,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
        norm: bool,
    ) -> FVector {
        let mut t = self.evaluate_derivative_position(self.convert_distance_to_key(d, lut), lut);
        if norm {
            t = safe_normal(t);
        }
        if sp == ESplineCoordinateSpace::World {
            t = scale_rotate(t, self.component_transform);
            if norm {
                t = safe_normal(t);
            }
        }
        t
    }

    /// Sample unnormalized spline tangent vector at `distance`.
    pub fn get_tangent_at_distance_along_spline(
        &self,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FVector {
        self.sample_tangent_impl(d, sp, lut, false)
    }

    /// Sample normalized spline forward direction at `distance`.
    pub fn get_direction_at_distance_along_spline(
        &self,
        d: f32,
        sp: ESplineCoordinateSpace,
        lut: bool,
    ) -> FVector {
        self.sample_tangent_impl(d, sp, lut, true)
    }

    /// Return final key domain value matching `GetFinalKeyTime<UseLUT>`.
    pub fn get_final_key_time(&self, use_lut: bool) -> f32 {
        if use_lut {
            1.0
        } else {
            self.spline_curves
                .position
                .points
                .last()
                .map_or(1.0, |p| p.in_val)
        }
    }

    /// Project a world location onto the spline and return its key parameter.
    pub fn find_input_key_closest_to_world_location(
        &self,
        world_pos: FVector,
        use_lut: bool,
    ) -> f32 {
        self.evaluate_find_nearest_position(
            self.component_transform.inverse_position(world_pos),
            use_lut,
        )
    }
}

/// Niagara data interface sampling splines in local or world coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceSpline {
    pub source_mode: ENDISplineSourceMode,
    pub spline_user_parameter: String,
    pub b_use_lut: bool,
    pub num_lut_steps: i32,
}

impl Default for UNiagaraDataInterfaceSpline {
    /// Construct Unreal's default spline data interface (`b_use_lut = false`, `256` LUT steps).
    fn default() -> Self {
        Self {
            source_mode: ENDISplineSourceMode::Default,
            spline_user_parameter: String::new(),
            b_use_lut: false,
            num_lut_steps: 256,
        }
    }
}

impl UNiagaraDataInterfaceSpline {
    /// Sample a 3D spline property by unit distance `[0..1]` into 3 VectorVM float registers.
    fn sample_vec3_impl<F>(
        &self,
        inst: &FNDISplineInstanceData,
        world_space: bool,
        context: &mut FVectorVMExternalFunctionContext,
        fallback: FVector,
        eval: F,
    ) where
        F: Fn(f32, ESplineCoordinateSpace) -> FVector,
    {
        let space = if world_space {
            ESplineCoordinateSpace::World
        } else {
            ESplineCoordinateSpace::Local
        };
        let unit_dist = context.get_next_register();
        let outs: [FVectorVMExternalRegister; 3] =
            std::array::from_fn(|_| context.get_next_register());
        let len = inst.get_spline_length(self.b_use_lut);
        for i in 0..context.get_num_instances() {
            let v = if inst.b_valid {
                eval(unit_dist.get_f32(i) * len, space)
            } else {
                fallback
            };
            for (reg, &val) in outs.iter().zip(v.iter()) {
                reg.set_f32(i, val as f32);
            }
        }
    }

    /// Sample spline position by unit distance `[0..1]` into 3 VectorVM float registers.
    pub fn sample_spline_position_by_unit_distance(
        &self,
        inst: &FNDISplineInstanceData,
        world_space: bool,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let fb = if world_space {
            inst.component_transform.translation
        } else {
            [0.0; 3]
        };
        self.sample_vec3_impl(inst, world_space, context, fb, |d, sp| {
            inst.get_location_at_distance_along_spline(d, sp, self.b_use_lut)
        });
    }

    /// Sample spline rotation quaternion by unit distance `[0..1]` into 4 VectorVM float registers.
    pub fn sample_spline_rotation_by_unit_distance(
        &self,
        inst: &FNDISplineInstanceData,
        world_space: bool,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let space = if world_space {
            ESplineCoordinateSpace::World
        } else {
            ESplineCoordinateSpace::Local
        };
        let unit_dist = context.get_next_register();
        let regs: [FVectorVMExternalRegister; 4] =
            std::array::from_fn(|_| context.get_next_register());
        let len = inst.get_spline_length(self.b_use_lut);
        for i in 0..context.get_num_instances() {
            let q = if inst.b_valid {
                inst.get_quaternion_at_distance_along_spline(
                    unit_dist.get_f32(i) * len,
                    space,
                    self.b_use_lut,
                )
            } else {
                FQuat([0.0, 0.0, 0.0, 1.0])
            };
            for (reg, &val) in regs.iter().zip(q.0.iter()) {
                reg.set_f32(i, val as f32);
            }
        }
    }

    /// Sample spline unit vector attribute (Up, Right, Direction, or Tangent) by unit distance.
    pub fn sample_spline_vector_by_unit_distance(
        &self,
        inst: &FNDISplineInstanceData,
        world_space: bool,
        kind: ESplineSampleVectorKind,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let fb = fallback_vector(kind, inst.component_transform, world_space);
        self.sample_vec3_impl(inst, world_space, context, fb, |d, sp| {
            inst.get_vector_kind_at_distance(kind, d, sp, self.b_use_lut)
        });
    }

    /// Compute closest unit distance `[0..1]` along the spline from world-space positions.
    pub fn find_closest_unit_distance_from_position_ws(
        &self,
        inst: &FNDISplineInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let ins: [FVectorVMExternalRegister; 3] =
            std::array::from_fn(|_| context.get_next_register());
        let out_u = context.get_next_register();
        let final_key_time = inst.get_final_key_time(self.b_use_lut);
        for i in 0..context.get_num_instances() {
            let pos = [
                ins[0].get_f32(i) as f64,
                ins[1].get_f32(i) as f64,
                ins[2].get_f32(i) as f64,
            ];
            let unit_d = if inst.b_valid && final_key_time > 0.0 {
                inst.find_input_key_closest_to_world_location(pos, self.b_use_lut) / final_key_time
            } else {
                0.0
            };
            out_u.set_f32(i, unit_d);
        }
    }

    /// Write `SplineLength` across all VectorVM instances.
    pub fn vm_get_spline_length(
        &self,
        inst: &FNDISplineInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_len = context.get_next_register();
        let length = if inst.b_valid {
            inst.get_spline_length(self.b_use_lut)
        } else {
            0.0
        };
        for i in 0..context.get_num_instances() {
            out_len.set_f32(i, length);
        }
    }

    /// Write 4x4 local-to-world or inverse-transposed matrix registers across VectorVM instances.
    pub fn write_matrix(matrix: &[[f32; 4]; 4], context: &mut FVectorVMExternalFunctionContext) {
        let regs: [FVectorVMExternalRegister; 16] =
            std::array::from_fn(|_| context.get_next_register());
        for i in 0..context.get_num_instances() {
            for (idx, item) in matrix.iter().flatten().enumerate() {
                regs[idx].set_f32(i, *item);
            }
        }
    }
}

/// Binary-search the segment index whose start key is less than or equal to `in_val`.
fn find_segment<T>(points: &[T], in_val: f32, key_of: fn(&T) -> f32) -> usize {
    points
        .partition_point(|p| key_of(p) <= in_val)
        .saturating_sub(1)
        .min(points.len().saturating_sub(2))
}

/// Compute squared Euclidean distance between two 3D points.
fn dist_sq(a: FVector, b: FVector) -> f64 {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    dx * dx + dy * dy + dz * dz
}

/// Normalize a 3D vector, returning zero if length squared is degenerate.
fn safe_normal(v: FVector) -> FVector {
    let sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if sq > 1.0e-12 {
        let inv = sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0; 3]
    }
}

/// Normalize a quaternion, returning identity when near zero magnitude.
fn normalize_quat(q: FQuat) -> FQuat {
    let sq = q.0.iter().map(|c| c * c).sum::<f64>();
    if sq > 1.0e-12 {
        let inv = sq.sqrt().recip();
        FQuat(q.0.map(|c| c * inv))
    } else {
        FQuat([0.0, 0.0, 0.0, 1.0])
    }
}

/// Return 3D cross product `a x b`.
fn cross3(a: FVector, b: FVector) -> FVector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Construct quaternion matching Unreal `FRotationMatrix::MakeFromXZ(XAxis, ZAxis)`.
fn quat_from_xz(x_axis: FVector, z_axis: FVector) -> FQuat {
    let nx = safe_normal(if dist_sq(x_axis, [0.0; 3]) > 1.0e-12 {
        x_axis
    } else {
        [1.0, 0.0, 0.0]
    });
    let zc = if dist_sq(z_axis, [0.0; 3]) > 1.0e-12 {
        z_axis
    } else {
        [0.0, 0.0, 1.0]
    };
    let mut ny = safe_normal(cross3(zc, nx));
    if dist_sq(ny, [0.0; 3]) <= 1.0e-12 {
        ny = safe_normal(cross3(
            if nx[2].abs() < 0.99 {
                [0.0, 0.0, 1.0]
            } else {
                [1.0, 0.0, 0.0]
            },
            nx,
        ));
    }
    let nz = cross3(nx, ny);
    FQuat::instance_transform([
        [nx[0], nx[1], nx[2], 0.0],
        [ny[0], ny[1], ny[2], 0.0],
        [nz[0], nz[1], nz[2], 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
    .map(|t| t.rotation)
    .unwrap_or(FQuat([0.0, 0.0, 0.0, 1.0]))
}

/// Rotate and scale a 3D tangent vector by `transform` without translation.
fn scale_rotate(v: FVector, transform: FTransform) -> FVector {
    transform
        .rotation
        .rotate(std::array::from_fn(|i| v[i] * transform.scale[i]))
}

/// Compute fallback basis vector when a spline instance is unbound.
fn fallback_vector(
    kind: ESplineSampleVectorKind,
    transform: FTransform,
    world_space: bool,
) -> FVector {
    let base = match kind {
        ESplineSampleVectorKind::Up => [0.0, 0.0, 1.0],
        ESplineSampleVectorKind::Right => [0.0, 1.0, 0.0],
        ESplineSampleVectorKind::Direction => [1.0, 0.0, 0.0],
        ESplineSampleVectorKind::Tangent => [0.0; 3],
    };
    match (world_space, kind) {
        (false, _) => base,
        (true, ESplineSampleVectorKind::Tangent) => scale_rotate(base, transform),
        (true, _) => safe_normal(scale_rotate(base, transform)),
    }
}

/// Convert `FTransform` to a row-major 4x4 matrix with scale matching Unreal `FMatrix`.
fn transform_to_matrix(transform: FTransform) -> [[f32; 4]; 4] {
    let x = transform.rotation.rotate([transform.scale[0], 0.0, 0.0]);
    let y = transform.rotation.rotate([0.0, transform.scale[1], 0.0]);
    let z = transform.rotation.rotate([0.0, 0.0, transform.scale[2]]);
    let t = transform.translation;
    [
        [x[0] as f32, x[1] as f32, x[2] as f32, 0.0],
        [y[0] as f32, y[1] as f32, y[2] as f32, 0.0],
        [z[0] as f32, z[1] as f32, z[2] as f32, 0.0],
        [t[0] as f32, t[1] as f32, t[2] as f32, 1.0],
    ]
}
