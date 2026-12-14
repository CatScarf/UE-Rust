use super::{FSettings, Point, add, body::FRigidBody, mul, sub};

pub(super) struct FPinConstraint {
    pub body: usize,
    pub offset: Point,
    pub goal: Point,
    pub strength: f64,
}

impl FPinConstraint {
    /// Rotate toward a weighted pin before removing its residual translation.
    pub fn solve(&self, bodies: &mut [FRigidBody], settings: &FSettings) {
        if self.strength <= 1e-4 {
            return;
        }
        let b = &mut bodies[self.body];
        let arm = b.rotation.rotate(self.offset);
        let error = sub(self.goal, add(b.position, arm));
        b.rotate(mul(error, self.strength), arm, settings);
        let residual = sub(self.goal, b.point(self.offset));
        b.position = add(
            b.position,
            mul(residual, self.strength * settings.relaxation),
        )
    }
}

pub(super) struct FJointConstraint {
    pub parent: usize,
    pub child: usize,
    pub start: Point,
    pub end: Point,
}

impl FJointConstraint {
    /// Split the joint error according to inverse mass and relax both unlocked bodies.
    pub fn solve(&self, bodies: &mut [FRigidBody], settings: &FSettings) {
        let a = &bodies[self.parent];
        let b = &bodies[self.child];
        let weight = a.inverse_mass + b.inverse_mass;
        if weight <= 1e-8 {
            return;
        }
        let x = a.rotation.rotate(self.start);
        let y = b.rotation.rotate(self.end);
        let error = sub(add(b.position, y), add(a.position, x));
        let ca = mul(error, a.inverse_mass / weight);
        let cb = mul(error, -b.inverse_mass / weight);
        let a = &mut bodies[self.parent];
        a.rotate(ca, x, settings);
        a.position = add(a.position, mul(ca, settings.relaxation));
        let b = &mut bodies[self.child];
        b.rotate(cb, y, settings);
        b.position = add(b.position, mul(cb, settings.relaxation));
    }

    /// Reconnect a child to its parent in root-to-leaf order.
    pub fn remove_stretch(&self, bodies: &mut [FRigidBody], amount: f64) {
        let correction = sub(
            bodies[self.parent].point(self.start),
            bodies[self.child].point(self.end),
        );
        let b = &mut bodies[self.child];
        b.position = add(b.position, mul(correction, amount))
    }
}
