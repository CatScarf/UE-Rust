use std::collections::BTreeMap;

use ue_core::transform::{FQuat, FTransform};

/// HLSL template shader path matching `NDISplineLocal::TemplateShaderFile`.
pub const NDI_SPLINE_TEMPLATE_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceSplineTemplate.ush";

/// Spline DI function version matching `FNiagaraSplineDIFunctionVersion::LWCConversion`.
pub const NDI_SPLINE_FUNC_VERSION_LATEST: u32 = 1;

/// Spline source resolution policy matching `ENDISpline_SourceMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENdiSplineSourceMode {
    #[default]
    Default,
    Source,
    AttachParentOnly,
    ParameterBindingOnly,
}

/// Spline coordinate space matching `ESplineCoordinateSpace`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSplineCoordinateSpace {
    #[default]
    Local,
    World,
}

/// Control point for a cubic Hermite spline curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraSplineControlPoint {
    pub in_val: f32,
    pub position: [f64; 3],
    pub arrive_tangent: [f64; 3],
    pub leave_tangent: [f64; 3],
    pub scale: [f64; 3],
    pub rotation: FQuat,
}

impl Default for FNiagaraSplineControlPoint {
    /// Construct a default origin control point.
    fn default() -> Self {
        Self {
            in_val: 0.0,
            position: [0.0, 0.0, 0.0],
            arrive_tangent: [0.0, 0.0, 0.0],
            leave_tangent: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        }
    }
}

/// Arc-length parameterized spline curves matching UE `FSplineCurves`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSplineCurves {
    pub version: u32,
    pub points: Vec<FNiagaraSplineControlPoint>,
    pub reparam_distances: Vec<f32>,
    pub reparam_keys: Vec<f32>,
    pub spline_length: f32,
}

impl FNiagaraSplineCurves {
    /// Construct a spline curve set from control points and build its arc-length reparam table.
    pub fn from_points(points: Vec<FNiagaraSplineControlPoint>, version: u32) -> Self {
        let mut curves = Self {
            version,
            points,
            reparam_distances: Vec::new(),
            reparam_keys: Vec::new(),
            spline_length: 0.0,
        };
        curves.rebuild_reparam_table(16);
        curves
    }

    /// Build piecewise linear distance->key reparameterization table (`ReparamTable`).
    pub fn rebuild_reparam_table(&mut self, steps_per_segment: usize) {
        self.reparam_distances.clear();
        self.reparam_keys.clear();
        self.spline_length = 0.0;
        if self.points.len() < 2 {
            if let Some(first) = self.points.first() {
                self.reparam_distances.push(0.0);
                self.reparam_keys.push(first.in_val);
            }
            return;
        }
        let steps = steps_per_segment.max(1);
        let mut accum_dist = 0.0f64;
        let mut prev_pos = self.points[0].position;
        self.reparam_distances.push(0.0);
        self.reparam_keys.push(self.points[0].in_val);
        for seg in 0..(self.points.len() - 1) {
            let k0 = self.points[seg].in_val;
            let k1 = self.points[seg + 1].in_val;
            for step in 1..=steps {
                let frac = step as f32 / steps as f32;
                let key = k0 + (k1 - k0) * frac;
                let pos = self.eval_position(key);
                let dx = pos[0] - prev_pos[0];
                let dy = pos[1] - prev_pos[1];
                let dz = pos[2] - prev_pos[2];
                accum_dist += (dx * dx + dy * dy + dz * dz).sqrt();
                self.reparam_distances.push(accum_dist as f32);
                self.reparam_keys.push(key);
                prev_pos = pos;
            }
        }
        self.spline_length = accum_dist as f32;
    }

    /// Convert arc-length distance to spline key using `reparam_distances` (`ReparamTable.Eval`).
    pub fn distance_to_key(&self, distance: f32) -> f32 {
        let n = self.reparam_distances.len();
        if n == 0 {
            return 0.0;
        }
        if n == 1 || distance <= self.reparam_distances[0] {
            return self.reparam_keys[0];
        }
        if distance >= self.reparam_distances[n - 1] {
            return self.reparam_keys[n - 1];
        }
        for i in 0..(n - 1) {
            let d0 = self.reparam_distances[i];
            let d1 = self.reparam_distances[i + 1];
            if distance >= d0 && distance <= d1 {
                let span = d1 - d0;
                let alpha = if span > 1e-6 {
                    (distance - d0) / span
                } else {
                    0.0
                };
                return self.reparam_keys[i]
                    + (self.reparam_keys[i + 1] - self.reparam_keys[i]) * alpha;
            }
        }
        self.reparam_keys[n - 1]
    }

    /// Evaluate cubic Hermite position at spline key (`Position.Eval`).
    pub fn eval_position(&self, key: f32) -> [f64; 3] {
        let n = self.points.len();
        if n == 0 {
            return [0.0, 0.0, 0.0];
        }
        if n == 1 || key <= self.points[0].in_val {
            return self.points[0].position;
        }
        if key >= self.points[n - 1].in_val {
            return self.points[n - 1].position;
        }
        let (p0, p1, dt, t) = self.locate_segment(key);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let mut out = [0.0; 3];
        for axis in 0..3 {
            out[axis] = h00 * p0.position[axis]
                + h10 * dt * p0.leave_tangent[axis]
                + h01 * p1.position[axis]
                + h11 * dt * p1.arrive_tangent[axis];
        }
        out
    }

    /// Evaluate cubic Hermite position derivative at spline key (`Position.EvalDerivative`).
    pub fn eval_derivative_position(&self, key: f32) -> [f64; 3] {
        let n = self.points.len();
        if n < 2 {
            return [0.0, 0.0, 0.0];
        }
        let clamped_key = key.clamp(self.points[0].in_val, self.points[n - 1].in_val);
        let (p0, p1, dt, t) = self.locate_segment(clamped_key);
        let t2 = t * t;
        let dh00 = 6.0 * t2 - 6.0 * t;
        let dh10 = 3.0 * t2 - 4.0 * t + 1.0;
        let dh01 = -6.0 * t2 + 6.0 * t;
        let dh11 = 3.0 * t2 - 2.0 * t;
        let inv_dt = if dt > 1e-8 { 1.0 / dt } else { 1.0 };
        let mut out = [0.0; 3];
        for axis in 0..3 {
            out[axis] = (dh00 * p0.position[axis]
                + dh10 * dt * p0.leave_tangent[axis]
                + dh01 * p1.position[axis]
                + dh11 * dt * p1.arrive_tangent[axis])
                * inv_dt;
        }
        out
    }

    /// Evaluate linear scale interpolation at spline key (`Scale.Eval`).
    pub fn eval_scale(&self, key: f32) -> [f64; 3] {
        let n = self.points.len();
        if n == 0 {
            return [1.0, 1.0, 1.0];
        }
        if n == 1 || key <= self.points[0].in_val {
            return self.points[0].scale;
        }
        if key >= self.points[n - 1].in_val {
            return self.points[n - 1].scale;
        }
        let (p0, p1, _dt, t) = self.locate_segment(key);
        [
            p0.scale[0] + (p1.scale[0] - p0.scale[0]) * t,
            p0.scale[1] + (p1.scale[1] - p0.scale[1]) * t,
            p0.scale[2] + (p1.scale[2] - p0.scale[2]) * t,
        ]
    }

    /// Evaluate normalized quaternion interpolation at spline key (`Rotation.Eval`).
    pub fn eval_rotation(&self, key: f32) -> FQuat {
        let n = self.points.len();
        if n == 0 {
            return FQuat([0.0, 0.0, 0.0, 1.0]);
        }
        if n == 1 || key <= self.points[0].in_val {
            return normalize_quat(self.points[0].rotation);
        }
        if key >= self.points[n - 1].in_val {
            return normalize_quat(self.points[n - 1].rotation);
        }
        let (p0, p1, _dt, t) = self.locate_segment(key);
        slerp_quat(p0.rotation, p1.rotation, t)
    }

    /// Find nearest spline key to `local_pos` via sampled reparam scan (`Position.FindNearest`).
    pub fn find_nearest_key(&self, local_pos: [f64; 3]) -> f32 {
        let mut best_dist_sq = f64::MAX;
        let mut best_key = 0.0f32;
        for &k in &self.reparam_keys {
            let p = self.eval_position(k);
            let d2 = dist_sq3(local_pos, p);
            if d2 < best_dist_sq {
                best_dist_sq = d2;
                best_key = k;
            }
        }
        best_key
    }

    /// Return final control point key time matching `GetFinalKeyTime<false>`.
    pub fn final_key_time(&self) -> f32 {
        self.points.last().map_or(1.0, |p| p.in_val)
    }

    /// Locate segment endpoints, span, and normalized `t` for `key`.
    fn locate_segment(
        &self,
        key: f32,
    ) -> (
        FNiagaraSplineControlPoint,
        FNiagaraSplineControlPoint,
        f64,
        f64,
    ) {
        let mut idx = 0usize;
        for i in 0..(self.points.len() - 1) {
            if key >= self.points[i].in_val && key <= self.points[i + 1].in_val {
                idx = i;
                break;
            }
        }
        let p0 = self.points[idx];
        let p1 = self.points[idx + 1];
        let dt = f64::from(p1.in_val - p0.in_val);
        let t = if dt > 1e-8 {
            (f64::from(key - p0.in_val) / dt).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p0, p1, dt, t)
    }
}

/// Precomputed uniform-distance spline LUT matching `FNiagaraDataInterfaceSplineLUT`.
#[derive(Clone, Debug)]
pub struct FNiagaraDataInterfaceSplineLut {
    pub positions: Vec<[f64; 3]>,
    pub scales: Vec<[f64; 3]>,
    pub rotations: Vec<FQuat>,
    pub spline_length: f32,
    pub spline_distance_step: f32,
    pub inv_spline_distance_step: f32,
    pub max_index: i32,
}

impl Default for FNiagaraDataInterfaceSplineLut {
    /// Construct an uninitialized LUT with `max_index = -1`.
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

impl FNiagaraDataInterfaceSplineLut {
    /// Bake uniformly spaced positions, scales, and rotations matching `BuildLUT`.
    pub fn build_lut(&mut self, curves: &FNiagaraSplineCurves, num_steps: usize) {
        let steps = num_steps.max(1);
        self.positions.clear();
        self.scales.clear();
        self.rotations.clear();
        self.max_index = (steps - 1) as i32;
        self.spline_length = curves.spline_length;
        self.spline_distance_step = if self.max_index > 0 {
            (1.0 / self.max_index as f32) * self.spline_length
        } else {
            0.0
        };
        self.inv_spline_distance_step = if self.spline_distance_step > 0.0 {
            1.0 / self.spline_distance_step
        } else {
            0.0
        };
        for i in 0..steps {
            let key = curves.distance_to_key(i as f32 * self.spline_distance_step);
            self.positions.push(curves.eval_position(key));
            self.scales.push(curves.eval_scale(key));
            self.rotations.push(curves.eval_rotation(key));
        }
    }

    /// Reset LUT buffers matching `Reset`.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Locate adjacent LUT indices and interpolation fraction matching `FindNeighborKeys`.
    pub fn find_neighbor_keys(&self, in_distance: f32) -> (i32, i32, f32) {
        let key = in_distance * self.inv_spline_distance_step;
        let prev = (key.floor() as i32).clamp(0, self.max_index.max(0));
        let next = (key.ceil() as i32).clamp(0, self.max_index.max(0));
        let alpha = key - key.floor();
        (prev, next, alpha)
    }
}

/// Per-instance spline runtime data matching `FNDISpline_InstanceData`.
#[derive(Clone, Debug)]
pub struct FNdiSplineInstanceData {
    pub valid: bool,
    pub component_id: Option<u64>,
    pub component_transform: FTransform,
    pub lwc_tile_offset: [f64; 3],
    pub default_up_vector: [f64; 3],
    pub spline_curves: FNiagaraSplineCurves,
    pub spline_curves_version: Option<u32>,
    pub spline_lut: FNiagaraDataInterfaceSplineLut,
    pub synced_gpu_copy: bool,
}

impl Default for FNdiSplineInstanceData {
    /// Construct an unbound spline instance state.
    fn default() -> Self {
        Self {
            valid: false,
            component_id: None,
            component_transform: FTransform::identity(),
            lwc_tile_offset: [0.0, 0.0, 0.0],
            default_up_vector: [0.0, 0.0, 1.0],
            spline_curves: FNiagaraSplineCurves::default(),
            spline_curves_version: None,
            spline_lut: FNiagaraDataInterfaceSplineLut::default(),
            synced_gpu_copy: false,
        }
    }
}

impl FNdiSplineInstanceData {
    /// Return spline length from LUT or exact curves (`GetSplineLength`).
    pub fn get_spline_length(&self, use_lut: bool) -> f32 {
        if !self.valid {
            return 0.0;
        }
        if use_lut {
            self.spline_lut.spline_length
        } else {
            self.spline_curves.spline_length
        }
    }

    /// Evaluate position at arc-length distance matching `GetLocationAtDistanceAlongSpline`.
    pub fn get_location_at_distance(
        &self,
        distance: f32,
        space: ENiagaraSplineCoordinateSpace,
        use_lut: bool,
    ) -> [f64; 3] {
        if !self.valid {
            return [0.0, 0.0, 0.0];
        }
        let local = if use_lut && self.spline_lut.max_index >= 0 {
            let (prev, next, alpha) = self.spline_lut.find_neighbor_keys(distance);
            let p0 = self.spline_lut.positions[prev as usize];
            let p1 = self.spline_lut.positions[next as usize];
            lerp3(p0, p1, f64::from(alpha))
        } else {
            let key = self.spline_curves.distance_to_key(distance);
            self.spline_curves.eval_position(key)
        };
        match space {
            ENiagaraSplineCoordinateSpace::Local => local,
            ENiagaraSplineCoordinateSpace::World => self.transform_position(local),
        }
    }

    /// Evaluate tangent derivative at arc-length distance matching `GetTangentAtDistanceAlongSpline`.
    pub fn get_tangent_at_distance(
        &self,
        distance: f32,
        space: ENiagaraSplineCoordinateSpace,
        use_lut: bool,
    ) -> [f64; 3] {
        if !self.valid {
            return [0.0, 0.0, 0.0];
        }
        let local = if use_lut && self.spline_lut.max_index >= 0 {
            let (mut prev, mut next, _) = self.spline_lut.find_neighbor_keys(distance);
            if next == prev {
                if next < self.spline_lut.max_index {
                    next += 1;
                } else if prev > 0 {
                    prev -= 1;
                } else {
                    return [0.0, 0.0, 0.0];
                }
            }
            sub3(
                self.spline_lut.positions[next as usize],
                self.spline_lut.positions[prev as usize],
            )
        } else {
            let key = self.spline_curves.distance_to_key(distance);
            self.spline_curves.eval_derivative_position(key)
        };
        match space {
            ENiagaraSplineCoordinateSpace::Local => local,
            ENiagaraSplineCoordinateSpace::World => self.transform_vector(local),
        }
    }

    /// Evaluate unit direction at arc-length distance matching `GetDirectionAtDistanceAlongSpline`.
    pub fn get_direction_at_distance(
        &self,
        distance: f32,
        space: ENiagaraSplineCoordinateSpace,
        use_lut: bool,
    ) -> [f64; 3] {
        if !self.valid {
            return [0.0, 1.0, 0.0];
        }
        let dir = safe_normal3(self.get_tangent_at_distance(
            distance,
            ENiagaraSplineCoordinateSpace::Local,
            use_lut,
        ));
        match space {
            ENiagaraSplineCoordinateSpace::Local => dir,
            ENiagaraSplineCoordinateSpace::World => safe_normal3(self.transform_vector(dir)),
        }
    }

    /// Evaluate closest unit distance `U` in `[0, 1]` matching `FindClosestUnitDistanceFromPositionWS`.
    pub fn find_closest_unit_distance_ws(&self, world_pos: [f64; 3], use_lut: bool) -> f32 {
        if !self.valid {
            return 0.0;
        }
        let local = self.inverse_transform_position(world_pos);
        if use_lut && !self.spline_lut.positions.is_empty() {
            let mut min_dist = f64::MAX;
            let mut nearest_idx = 0usize;
            for (i, &p) in self.spline_lut.positions.iter().enumerate() {
                let d2 = dist_sq3(local, p);
                if d2 < min_dist {
                    min_dist = d2;
                    nearest_idx = i;
                }
            }
            let denom = self.spline_lut.positions.len().saturating_sub(1);
            if nearest_idx > 0 && denom > 0 {
                nearest_idx as f32 / denom as f32
            } else {
                0.0
            }
        } else {
            let key = self.spline_curves.find_nearest_key(local);
            let final_k = self.spline_curves.final_key_time();
            if final_k > 0.0 { key / final_k } else { 0.0 }
        }
    }

    /// Transform a local point into world space using `component_transform`.
    fn transform_position(&self, local: [f64; 3]) -> [f64; 3] {
        let scaled = [
            local[0] * self.component_transform.scale[0],
            local[1] * self.component_transform.scale[1],
            local[2] * self.component_transform.scale[2],
        ];
        let rotated = self.component_transform.rotation.rotate(scaled);
        [
            rotated[0] + self.component_transform.translation[0],
            rotated[1] + self.component_transform.translation[1],
            rotated[2] + self.component_transform.translation[2],
        ]
    }

    /// Transform a local vector into world space with scale and rotation.
    fn transform_vector(&self, local: [f64; 3]) -> [f64; 3] {
        let scaled = [
            local[0] * self.component_transform.scale[0],
            local[1] * self.component_transform.scale[1],
            local[2] * self.component_transform.scale[2],
        ];
        self.component_transform.rotation.rotate(scaled)
    }

    /// Inverse-transform a world position into spline local space.
    fn inverse_transform_position(&self, world: [f64; 3]) -> [f64; 3] {
        let shifted = [
            world[0] - self.component_transform.translation[0],
            world[1] - self.component_transform.translation[1],
            world[2] - self.component_transform.translation[2],
        ];
        let unrotated = self.component_transform.rotation.inverse().rotate(shifted);
        [
            if self.component_transform.scale[0].abs() > 1e-8 {
                unrotated[0] / self.component_transform.scale[0]
            } else {
                0.0
            },
            if self.component_transform.scale[1].abs() > 1e-8 {
                unrotated[1] / self.component_transform.scale[1]
            } else {
                0.0
            },
            if self.component_transform.scale[2].abs() > 1e-8 {
                unrotated[2] / self.component_transform.scale[2]
            } else {
                0.0
            },
        ]
    }
}

/// Render-thread GPU LUT mirror matching `FNDISpline_InstanceData_RenderThread`.
#[derive(Clone, Debug, Default)]
pub struct FNdiSplineInstanceDataRenderThread {
    pub default_up_vector: [f32; 3],
    pub spline_length: f32,
    pub spline_distance_step: f32,
    pub inv_spline_distance_step: f32,
    pub max_index: i32,
    pub positions_lut: Vec<[f32; 4]>,
    pub scales_lut: Vec<[f32; 4]>,
    pub rotations_lut: Vec<[f32; 4]>,
}

/// Niagara spline data interface matching UE `UNiagaraDataInterfaceSpline`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceSpline {
    pub source_mode: ENdiSplineSourceMode,
    pub use_lut: bool,
    pub num_lut_steps: usize,
    pub disable_cpu_luts: bool,
    pub proxy_data_rt: BTreeMap<u64, FNdiSplineInstanceDataRenderThread>,
}

impl Default for UNiagaraDataInterfaceSpline {
    /// Construct UE defaults (`bUseLUT = false`, `NumLUTSteps = 256`).
    fn default() -> Self {
        Self {
            source_mode: ENdiSplineSourceMode::Default,
            use_lut: false,
            num_lut_steps: 256,
            disable_cpu_luts: false,
            proxy_data_rt: BTreeMap::new(),
        }
    }
}

impl UNiagaraDataInterfaceSpline {
    /// Resolve spline curves, rebuild LUT on version change, and push GPU buffers (`PerInstanceTick`).
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        inst: &mut FNdiSplineInstanceData,
        component_id: Option<u64>,
        component_transform: FTransform,
        curves: Option<&FNiagaraSplineCurves>,
        used_with_gpu: bool,
    ) -> bool {
        if inst.component_id != component_id {
            inst.component_id = component_id;
            inst.spline_curves_version = None;
        }
        let Some(src_curves) = curves else {
            inst.valid = false;
            return false;
        };
        inst.valid = true;
        inst.component_transform = component_transform;
        let mut should_build_lut = (self.use_lut || used_with_gpu) && inst.spline_lut.max_index < 0;
        if inst.spline_curves_version != Some(src_curves.version) {
            inst.spline_curves = src_curves.clone();
            inst.spline_curves_version = Some(src_curves.version);
            inst.synced_gpu_copy = false;
            inst.spline_lut.reset();
            should_build_lut = self.use_lut || used_with_gpu;
        }
        if should_build_lut {
            let steps = if self.use_lut {
                self.num_lut_steps
            } else {
                256
            };
            inst.spline_lut.build_lut(&inst.spline_curves, steps);
        }
        if used_with_gpu && !inst.synced_gpu_copy && inst.spline_lut.max_index >= 0 {
            inst.synced_gpu_copy = true;
            self.proxy_data_rt.insert(
                system_instance_id,
                FNdiSplineInstanceDataRenderThread {
                    default_up_vector: [
                        inst.default_up_vector[0] as f32,
                        inst.default_up_vector[1] as f32,
                        inst.default_up_vector[2] as f32,
                    ],
                    spline_length: inst.spline_lut.spline_length,
                    spline_distance_step: inst.spline_lut.spline_distance_step,
                    inv_spline_distance_step: inst.spline_lut.inv_spline_distance_step,
                    max_index: inst.spline_lut.max_index,
                    positions_lut: inst
                        .spline_lut
                        .positions
                        .iter()
                        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32, 1.0])
                        .collect(),
                    scales_lut: inst
                        .spline_lut
                        .scales
                        .iter()
                        .map(|s| [s[0] as f32, s[1] as f32, s[2] as f32, 1.0])
                        .collect(),
                    rotations_lut: inst
                        .spline_lut
                        .rotations
                        .iter()
                        .map(|q| [q.0[0] as f32, q.0[1] as f32, q.0[2] as f32, q.0[3] as f32])
                        .collect(),
                },
            );
        }
        false
    }

    /// Return whether CPU sampling should use the precomputed LUT.
    pub fn should_use_cpu_lut(&self) -> bool {
        self.use_lut && !self.disable_cpu_luts
    }

    /// Sample spline position by unit distance `u` in `[0, 1]` (`SampleSplinePositionByUnitDistance`).
    pub fn sample_position_by_unit_distance(
        &self,
        inst: &FNdiSplineInstanceData,
        u: f32,
        world_space: bool,
    ) -> [f64; 3] {
        let use_lut = self.should_use_cpu_lut();
        let len = inst.get_spline_length(use_lut);
        let space = if world_space {
            ENiagaraSplineCoordinateSpace::World
        } else {
            ENiagaraSplineCoordinateSpace::Local
        };
        inst.get_location_at_distance(u * len, space, use_lut)
    }

    /// Return whether a GPU function name is supported matching `GetFunctionHLSL`.
    pub fn supports_function_hlsl(&self, function_name: &str) -> bool {
        matches!(
            function_name,
            "SampleSplinePositionByUnitDistance"
                | "SampleSplinePositionByUnitDistanceWS"
                | "SampleSplineRotationByUnitDistance"
                | "SampleSplineRotationByUnitDistanceWS"
                | "SampleSplineDirectionByUnitDistance"
                | "SampleSplineDirectionByUnitDistanceWS"
                | "SampleSplineUpVectorByUnitDistance"
                | "SampleSplineUpVectorByUnitDistanceWS"
                | "SampleSplineRightVectorByUnitDistance"
                | "SampleSplineRightVectorByUnitDistanceWS"
                | "SampleSplineTangentByUnitDistance"
                | "SampleSplineTangentByUnitDistanceWS"
                | "GetSplineLocalToWorld"
                | "GetSplineLocalToWorldInverseTransposed"
                | "FindClosestUnitDistanceFromPositionWS"
                | "GetSplineLength"
        )
    }
}

/// Linearly interpolate two 3D vectors.
fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Subtract two 3D vectors.
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Squared Euclidean distance between two 3D points.
fn dist_sq3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// Return unit-length 3D vector or zero vector if degenerate.
fn safe_normal3(v: [f64; 3]) -> [f64; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > 1e-12 {
        let inv = 1.0 / len_sq.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// Normalize a quaternion to unit length.
fn normalize_quat(q: FQuat) -> FQuat {
    let n = (q.0[0] * q.0[0] + q.0[1] * q.0[1] + q.0[2] * q.0[2] + q.0[3] * q.0[3]).sqrt();
    if n > 1e-12 {
        FQuat([q.0[0] / n, q.0[1] / n, q.0[2] / n, q.0[3] / n])
    } else {
        FQuat([0.0, 0.0, 0.0, 1.0])
    }
}

/// Spherical linear interpolation between two quaternions.
fn slerp_quat(a: FQuat, b: FQuat, t: f64) -> FQuat {
    let mut dot = a.0[0] * b.0[0] + a.0[1] * b.0[1] + a.0[2] * b.0[2] + a.0[3] * b.0[3];
    let mut b_adj = b.0;
    if dot < 0.0 {
        dot = -dot;
        for c in &mut b_adj {
            *c = -*c;
        }
    }
    if dot > 0.9995 {
        return normalize_quat(FQuat([
            a.0[0] + (b_adj[0] - a.0[0]) * t,
            a.0[1] + (b_adj[1] - a.0[1]) * t,
            a.0[2] + (b_adj[2] - a.0[2]) * t,
            a.0[3] + (b_adj[3] - a.0[3]) * t,
        ]));
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin_theta = theta.sin();
    let w0 = ((1.0 - t) * theta).sin() / sin_theta;
    let w1 = (t * theta).sin() / sin_theta;
    normalize_quat(FQuat([
        w0 * a.0[0] + w1 * b_adj[0],
        w0 * a.0[1] + w1 * b_adj[1],
        w0 * a.0[2] + w1 * b_adj[2],
        w0 * a.0[3] + w1 * b_adj[3],
    ]))
}
