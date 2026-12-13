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
    remainder: f32,
}

impl Default for FWidget {
    /// Start with the translation gizmo and the default editor snap intervals.
    fn default() -> Self {
        Self {
            mode: EWidgetMode::Translate,
            local: false,
            snapping: [true; 3],
            increments: [10., 10., 0.25],
            remainder: 0.,
        }
    }
}

impl FWidget {
    /// Clear the sub-step drag distance before a new gesture.
    pub fn begin(&mut self) {
        self.remainder = 0.;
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
