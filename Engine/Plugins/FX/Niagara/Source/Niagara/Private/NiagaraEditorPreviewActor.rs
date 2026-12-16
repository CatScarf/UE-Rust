use std::f64::consts::TAU;

use ue_core::transform::FQuat;

/// Playback wrap mode matching `ENiagaraEditorPreviewActorPlaybackType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraEditorPreviewActorPlaybackType {
    #[default]
    Once,
    Looping,
    PingPong,
}

/// Preview motion path shape matching `ENiagaraEditorPreviewActorShapeType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraEditorPreviewActorShapeType {
    #[default]
    Circle,
    Square,
    Triangle,
    Custom,
}

/// Rotation alignment mode matching `ENiagaraEditorPreviewActorRotationMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraEditorPreviewActorRotationMode {
    #[default]
    None,
    DirectionOfTravel,
}

/// Preview actor driving Niagara component motion paths matching `ANiagaraEditorPreviewActor`.
#[derive(Clone, Debug)]
pub struct ANiagaraEditorPreviewActor {
    pub motion_type: ENiagaraEditorPreviewActorShapeType,
    pub playback_type: ENiagaraEditorPreviewActorPlaybackType,
    pub rotation_mode: ENiagaraEditorPreviewActorRotationMode,
    pub motion_duration: f32,
    pub shape_tension: f64,
    pub square_size: [f64; 2],
    pub triangle_size: [f64; 2],
    pub circle_radius: f64,
    pub circle_end_radius: Option<f64>,
    pub circle_rotation_rate: Option<f64>,
    pub custom_shape_points: Vec<[f64; 3]>,
    pub shape_scale: [f64; 3],
    pub shape_rotation: FQuat,
    pub relative_location: [f64; 3],
    pub relative_rotation: FQuat,
}

impl Default for ANiagaraEditorPreviewActor {
    /// Construct preview actor defaults matching `ANiagaraEditorPreviewActor` constructor.
    fn default() -> Self {
        Self {
            motion_type: ENiagaraEditorPreviewActorShapeType::Circle,
            playback_type: ENiagaraEditorPreviewActorPlaybackType::Looping,
            rotation_mode: ENiagaraEditorPreviewActorRotationMode::None,
            motion_duration: 5.0,
            shape_tension: 1.0,
            square_size: [200.0, 200.0],
            triangle_size: [200.0, 200.0],
            circle_radius: 200.0,
            circle_end_radius: None,
            circle_rotation_rate: None,
            custom_shape_points: vec![[-200.0, 0.0, 0.0], [200.0, 0.0, 0.0]],
            shape_scale: [1.0, 1.0, 1.0],
            shape_rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
            relative_location: [0.0, 0.0, 0.0],
            relative_rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        }
    }
}

impl ANiagaraEditorPreviewActor {
    /// Evaluate Catmull-Rom / cardinal spline interpolation matching `InterpolatePoints`.
    pub fn interpolate_points(
        shape_u: f32,
        shape_points: &[[f64; 3]],
        playback_type: ENiagaraEditorPreviewActorPlaybackType,
        tension: f64,
    ) -> Option<[f64; 3]> {
        let num_points = shape_points.len() as i32;
        if num_points == 0 {
            return None;
        }
        let max_idx = num_points - 1;
        let (points, interp) = match playback_type {
            ENiagaraEditorPreviewActorPlaybackType::Once => {
                let point_u = f64::from(shape_u) * f64::from(max_idx);
                let point = point_u.floor() as i32;
                let p = [
                    shape_points[(point - 1).clamp(0, max_idx) as usize],
                    shape_points[point.clamp(0, max_idx) as usize],
                    shape_points[(point + 1).clamp(0, max_idx) as usize],
                    shape_points[(point + 2).clamp(0, max_idx) as usize],
                ];
                (p, ue_fractional(point_u))
            }
            ENiagaraEditorPreviewActorPlaybackType::Looping => {
                let point_u = f64::from(shape_u) * f64::from(num_points);
                let point = (point_u.floor() as i32) + num_points;
                let p = [
                    shape_points[(point - 1).rem_euclid(num_points) as usize],
                    shape_points[point.rem_euclid(num_points) as usize],
                    shape_points[(point + 1).rem_euclid(num_points) as usize],
                    shape_points[(point + 2).rem_euclid(num_points) as usize],
                ];
                (p, ue_fractional(point_u))
            }
            ENiagaraEditorPreviewActorPlaybackType::PingPong => {
                let point_u = f64::from(shape_u) * f64::from(max_idx);
                let point = point_u.floor() as i32;
                let p = [
                    shape_points[(point - 1).rem_euclid(num_points) as usize],
                    shape_points[point.rem_euclid(num_points) as usize],
                    shape_points[(point + 1).rem_euclid(num_points) as usize],
                    shape_points[(point + 2).rem_euclid(num_points) as usize],
                ];
                (p, ue_fractional(point_u))
            }
        };

        let t = ue_fractional(interp);
        let t2 = t * t;
        let t3 = t2 * t;
        let c1 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let c2 = -2.0 * t3 + 3.0 * t2;
        let c3 = t3 - 2.0 * t2 + t;
        let c4 = t3 - t2;

        let mut out = [0.0; 3];
        for axis in 0..3 {
            let mut v = c1 * points[1][axis] + c2 * points[2][axis];
            v += tension * c3 * (points[2][axis] - points[0][axis]);
            v += tension * c4 * (points[3][axis] - points[1][axis]);
            out[axis] = v * 0.5;
        }
        Some(out)
    }

    /// Evaluate shape position at normalized motion time matching `InternalCalculateLocation`.
    pub fn internal_calculate_location(&self, motion_time: f32) -> Option<[f64; 3]> {
        match self.motion_type {
            ENiagaraEditorPreviewActorShapeType::Square => {
                let hx = self.square_size[0] * 0.5;
                let hy = self.square_size[1] * 0.5;
                let pts = [
                    [-hx, -hy, 0.0],
                    [hx, -hy, 0.0],
                    [hx, hy, 0.0],
                    [-hx, hy, 0.0],
                ];
                Self::interpolate_points(motion_time, &pts, self.playback_type, self.shape_tension)
            }
            ENiagaraEditorPreviewActorShapeType::Triangle => {
                let hx = self.triangle_size[0] * 0.5;
                let hy = self.triangle_size[1] * 0.5;
                let pts = [[0.0, -hy, 0.0], [hx, hy, 0.0], [-hx, hy, 0.0]];
                Self::interpolate_points(motion_time, &pts, self.playback_type, self.shape_tension)
            }
            ENiagaraEditorPreviewActorShapeType::Circle => {
                let r = self.circle_rotation_rate.unwrap_or(1.0);
                let angle = f64::from(motion_time) * r * TAU;
                let end_r = self.circle_end_radius.unwrap_or(self.circle_radius);
                let radius =
                    self.circle_radius + (end_r - self.circle_radius) * f64::from(motion_time);
                Some([angle.sin() * radius, angle.cos() * radius, 0.0])
            }
            ENiagaraEditorPreviewActorShapeType::Custom => Self::interpolate_points(
                motion_time,
                &self.custom_shape_points,
                self.playback_type,
                self.shape_tension,
            ),
        }
    }

    /// Advance preview component transform for system age matching `ANiagaraEditorPreviewActor::Tick`.
    pub fn tick_for_system_age(&mut self, current_time: f32) {
        if self.motion_duration <= 0.0 {
            return;
        }
        let curr_t = wrap_motion_time(current_time / self.motion_duration, self.playback_type);
        let next_t = wrap_motion_time(
            (current_time + 0.1) / self.motion_duration,
            self.playback_type,
        );

        let curr_loc = self.internal_calculate_location(curr_t);
        let curr_rot = match self.rotation_mode {
            ENiagaraEditorPreviewActorRotationMode::None => Some(FQuat([0.0, 0.0, 0.0, 1.0])),
            ENiagaraEditorPreviewActorRotationMode::DirectionOfTravel => {
                let next_loc = self.internal_calculate_location(next_t);
                match (curr_loc, next_loc) {
                    (Some(c), Some(n)) => {
                        let dx = n[0] - c[0];
                        let dy = n[1] - c[1];
                        if dx * dx + dy * dy > 1.0e-12 {
                            let yaw_deg = dy.atan2(dx).to_degrees();
                            Some(FQuat::from_rotator([0.0, yaw_deg, 0.0]))
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
        };

        if let Some(loc) = curr_loc {
            let rotated = self.shape_rotation.rotate(loc);
            self.relative_location = [
                rotated[0] * self.shape_scale[0],
                rotated[1] * self.shape_scale[1],
                rotated[2] * self.shape_scale[2],
            ];
        }
        if let Some(rot) = curr_rot {
            self.relative_rotation = self.shape_rotation.compose(rot);
        }
    }
}

/// Fractional part matching UE `FMath::Fractional(v) = v - floor(v)`.
fn ue_fractional(v: f64) -> f64 {
    v - v.floor()
}

/// Apply Once/Looping/PingPong playback wrapping matching `ANiagaraEditorPreviewActor::Tick`.
fn wrap_motion_time(t: f32, playback: ENiagaraEditorPreviewActorPlaybackType) -> f32 {
    match playback {
        ENiagaraEditorPreviewActorPlaybackType::Once => t.clamp(0.0, 1.0),
        ENiagaraEditorPreviewActorPlaybackType::Looping => t - t.floor(),
        ENiagaraEditorPreviewActorPlaybackType::PingPong => {
            let frac = t - t.floor();
            if ((t.floor() as i32) & 1) == 0 {
                frac
            } else {
                1.0 - frac
            }
        }
    }
}
