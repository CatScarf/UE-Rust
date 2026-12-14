use super::{FSettings, Point, add, length, mul, sub};
use ue_core::transform::{FQuat, FTransform};

pub(super) struct FRigidBody {
    pub position: Point,
    pub rotation: FQuat,
    pub inverse_mass: f64,
    pub pivot: Point,
    pub bone: usize,
}

impl FRigidBody {
    /// Derive the centroid and mass from only the child links participating in the solve.
    pub fn new(bone: usize, children: &[usize], pose: &[FTransform], settings: &FSettings) -> Self {
        let input = pose[bone];
        let mut sum = input.translation;
        let mut mass = 0.;
        for &child in children {
            let p = pose[child].translation;
            sum = add(sum, p);
            mass += length(sub(p, input.translation))
        }
        let position = mul(sum, 1. / (1 + children.len()) as f64);
        let inverse_mass = if bone == settings.root {
            0.
        } else {
            1. / (mass * settings.mass_multiplier * 100.).max(0.5)
        };
        let pivot = input
            .rotation
            .inverse()
            .rotate(sub(input.translation, position));
        Self {
            position,
            rotation: input.rotation,
            inverse_mass,
            pivot,
            bone,
        }
    }

    /// Convert a joint or effector attachment into centroid-relative coordinates.
    pub fn local(&self, p: Point) -> Point {
        self.rotation.inverse().rotate(sub(p, self.position))
    }

    /// Project a stored attachment back into the solver's component space.
    pub fn point(&self, offset: Point) -> Point {
        add(self.position, self.rotation.rotate(offset))
    }

    /// Apply the torque from a positional correction and bound the quaternion integration step.
    pub fn rotate(&mut self, push: Point, arm: Point, s: &FSettings) {
        if self.inverse_mass == 0. {
            return;
        }
        let [x, y, z] = arm;
        let [u, v, w] = push;
        let mut omega = mul(
            [y * w - z * v, z * u - x * w, x * v - y * u],
            self.inverse_mass * s.relaxation,
        );
        let size = length(omega);
        if size > s.max_angle && size > 0. {
            omega = mul(omega, s.max_angle / size)
        }
        let [x, y, z] = omega;
        let delta = FQuat([x, y, z, 0.]).compose(self.rotation);
        let next: [f64; 4] = std::array::from_fn(|i| self.rotation.0[i] + 0.5 * delta.0[i]);
        let norm = next.iter().map(|x| x * x).sum::<f64>().sqrt();
        self.rotation = FQuat(next.map(|v| v / norm));
    }
}
