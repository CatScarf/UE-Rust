use ue_core::transform::{FQuat, FTransform};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EWidgetMode {
    Select,
    Translate,
    Rotate,
    Scale,
}

#[derive(Clone, Copy)]
pub struct FWidget {
    pub mode: EWidgetMode,
    pub local: bool,
    pub snapping: [bool; 3],
    pub increments: [f32; 3],
    pub surface: FSnapToSurfaceSettings,
    screen_pixels: [f64; 2],
    remainder: f32,
}

#[derive(Clone, Copy)]
pub struct FSnapToSurfaceSettings {
    pub enabled: bool,
    pub offset: f64,
    pub rotate: bool,
}

impl Default for FSnapToSurfaceSettings {
    /// Keep normal alignment ready while surface snapping is disabled.
    fn default() -> Self {
        Self {
            enabled: false,
            offset: 0.,
            rotate: true,
        }
    }
}

impl FSnapToSurfaceSettings {
    /// Align static mesh local up to a surface by pitching first and then correcting world yaw.
    pub fn align(self, pose: &mut FTransform, hit: [f64; 3], normal: [f64; 3]) {
        pose.translation = std::array::from_fn(|i| hit[i] + normal[i] * self.offset);
        if !self.rotate {
            return;
        }
        let [x, y, z, w] = pose.rotation.0;
        let inverse = FQuat([-x, -y, -z, w]);
        let up = [0., 0., 1.];
        let target = inverse.rotate(normal);
        let mut reference = inverse.rotate(up);
        if target[2] > 1. - 1e-4 {
            return;
        }
        if target[2] < -1. + 1e-4 {
            let delta = [-target[1], target[0], 0., 1. + target[2]];
            let length = delta.iter().map(|v| v * v).sum::<f64>().sqrt();
            pose.rotation = pose.rotation.compose(if length < 1e-8 {
                FQuat([0., 1., 0., 0.])
            } else {
                FQuat(delta.map(|v| v / length))
            });
            return;
        }
        if reference[2].abs() > 0.7 {
            reference = target;
        }
        let dot = reference
            .iter()
            .zip(target)
            .map(|(a, b)| a * b)
            .sum::<f64>();
        let pitch = dot.clamp(-1., 1.).acos() - reference[2].clamp(-1., 1.).acos();
        let (sin, cos) = (pitch / 2.).sin_cos();
        let k = sin / reference[0].hypot(reference[1]);
        let pitched = pose
            .rotation
            .compose(FQuat([reference[1] * k, -reference[0] * k, 0., cos]));
        let axis = pitched.rotate(up);
        let yaw = normal[1].atan2(normal[0]) - axis[1].atan2(axis[0]);
        let (s, c) = (yaw / 2.).sin_cos();
        pose.rotation = if normal[0].hypot(normal[1]) < 1e-8 {
            pitched
        } else {
            FQuat([0., 0., s, c]).compose(pitched)
        };
    }
}

impl Default for FWidget {
    /// Start with the translation gizmo and the default editor snap intervals.
    fn default() -> Self {
        Self {
            mode: EWidgetMode::Translate,
            local: false,
            snapping: [true; 3],
            increments: [10., 10., 0.25],
            surface: Default::default(),
            screen_pixels: [0.; 2],
            remainder: 0.,
        }
    }
}

impl FWidget {
    /// Clear the sub-step drag distance before a new gesture.
    pub fn begin(&mut self) {
        self.remainder = 0.;
        self.screen_pixels = [0.; 2];
    }

    /// Convert cumulative cursor movement to a snapped translation on the view plane.
    pub fn screen_delta(
        &mut self,
        view: &ue_engine::FSceneView,
        pivot: [f64; 3],
        dx: i32,
        dy: i32,
    ) -> [f64; 3] {
        self.screen_pixels[0] += f64::from(dx);
        self.screen_pixels[1] -= f64::from(dy);
        let depth = if view.parallel {
            1.
        } else {
            (0..3)
                .map(|i| (pivot[i] - f64::from(view.origin[i])) * f64::from(view.forward[i]))
                .sum()
        };
        let step = f64::from(self.increments[0]);
        std::array::from_fn(|i| {
            let distance = (self.screen_pixels[0] * f64::from(view.right[i])
                + self.screen_pixels[1] * f64::from(view.up[i]))
                * depth
                / f64::from(view.focal);
            if self.snapping[0] && step > 0. {
                (distance / step + 0.5).floor() * step
            } else {
                distance
            }
        })
    }

    /// Return the active unit vector in world coordinates.
    pub fn axis(&self, t: FTransform, axis: usize) -> [f32; 3] {
        let mut v = [0.; 3];
        v[axis] = 1.;
        if self.local || self.mode == EWidgetMode::Scale {
            v = t.rotation.rotate(v);
        }
        v.map(|x| x as f32)
    }

    /// Apply the primary widget delta to another actor around the shared pivot.
    pub fn follow_drag(
        &self,
        old: FTransform,
        next: FTransform,
        mut pose: FTransform,
    ) -> FTransform {
        let inverse = |q: FQuat| {
            let [x, y, z, w] = q.0;
            FQuat([-x, -y, -z, w])
        };
        let mut offset = std::array::from_fn(|i| pose.translation[i] - old.translation[i]);
        match self.mode {
            EWidgetMode::Rotate => {
                let rotation = next.rotation.compose(inverse(old.rotation));
                pose.rotation = rotation.compose(pose.rotation);
                offset = rotation.rotate(offset);
            }
            EWidgetMode::Scale => {
                let mut local = inverse(pose.rotation).rotate(offset);
                for (i, value) in local.iter_mut().enumerate() {
                    let initial = pose.scale[i];
                    pose.scale[i] += next.scale[i] - old.scale[i];
                    if initial != 0. {
                        *value *= pose.scale[i] / initial;
                    }
                }
                offset = pose.rotation.rotate(local);
            }
            EWidgetMode::Translate | EWidgetMode::Select => {}
        }
        pose.translation = std::array::from_fn(|i| next.translation[i] + offset[i]);
        pose
    }

    /// Accumulate fractional mouse motion and apply the resulting transform at the actor pivot.
    pub fn drag(&mut self, t: &mut FTransform, axis: usize, units: f32, pixels: f32) -> bool {
        if axis >= 3 || !units.is_finite() || !pixels.is_finite() {
            return false;
        }
        let (slot, mut delta) = match self.mode {
            EWidgetMode::Select => return false,
            EWidgetMode::Translate => (0, units),
            EWidgetMode::Rotate => (1, pixels),
            EWidgetMode::Scale => (2, pixels * 0.01),
        };
        if self.snapping[slot] {
            let step = self.increments[slot];
            self.remainder += delta;
            delta = (self.remainder / step).round() * step;
            self.remainder -= delta;
        }
        if delta == 0. {
            return false;
        }
        match self.mode {
            EWidgetMode::Translate => {
                let direction = self.axis(*t, axis);
                for (d, u) in t.translation.iter_mut().zip(direction) {
                    *d += f64::from(delta * u);
                }
            }
            EWidgetMode::Rotate => {
                let mut angles = [0.; 3];
                angles[[2, 0, 1][axis]] = f64::from(delta);
                let q = FQuat::from_rotator(angles);
                t.rotation = if self.local {
                    t.rotation.compose(q)
                } else {
                    q.compose(t.rotation)
                };
            }
            EWidgetMode::Scale => {
                let next = t.scale[axis] + f64::from(delta);
                if next.abs() < 1e-5 {
                    return false;
                }
                t.scale[axis] = next;
            }
            EWidgetMode::Select => return false,
        }
        true
    }
}
