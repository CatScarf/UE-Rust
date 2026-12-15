use ue_core::transform::FVector;

use crate::{FAABB3, FCapsule};

impl FCapsule {
    /// Construct a vertical capsule, rejecting invalid radii and heights.
    pub fn new(radius: f64, half_height: f64) -> Result<Self, String> {
        let capsule = Self {
            radius,
            half_height,
        };
        if capsule.is_valid() {
            Ok(capsule)
        } else {
            Err(format!(
                "Invalid capsule radius {radius} or half height {half_height}"
            ))
        }
    }

    /// Report whether the capsule has finite dimensions and a valid segment.
    pub fn is_valid(&self) -> bool {
        self.radius.is_finite()
            && self.half_height.is_finite()
            && self.radius > 0.
            && self.half_height >= self.radius
    }

    /// Compute the half length of the central segment along local Z.
    pub fn axis_half_length(&self) -> f64 {
        (self.half_height - self.radius).max(0.)
    }

    /// Compute the local segment endpoints from top to bottom.
    pub fn segment(&self) -> (FVector, FVector) {
        let axis = self.axis_half_length();
        ([0., 0., -axis], [0., 0., axis])
    }

    /// Clamp a point to the nearest location on the central segment.
    pub fn closest_point_on_segment(&self, point: FVector) -> FVector {
        let axis = self.axis_half_length();
        [0., 0., point[2].clamp(-axis, axis)]
    }

    /// Select the capsule point furthest along a local direction.
    pub fn support(&self, direction: FVector) -> Option<FVector> {
        let magnitude = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return None;
        }
        let axis = self.axis_half_length();
        let cap = if direction[2] >= 0. { axis } else { -axis };
        Some(std::array::from_fn(|index| {
            direction[index] / magnitude * self.radius + if index == 2 { cap } else { 0. }
        }))
    }

    /// Compute the signed distance from a point, negative when inside the capsule.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        self.phi_with_normal(point).0
    }

    /// Compute the signed distance and outward normal for a point.
    pub fn phi_with_normal(&self, point: FVector) -> (f64, FVector) {
        let closest = self.closest_point_on_segment(point);
        let offset: FVector = std::array::from_fn(|axis| point[axis] - closest[axis]);
        let distance = offset[0].hypot(offset[1]).hypot(offset[2]);
        if distance <= f64::EPSILON {
            return (-self.radius, [1., 0., 0.]);
        }
        (distance - self.radius, offset.map(|value| value / distance))
    }

    /// Report whether a point lies inside or on the capsule.
    pub fn contains(&self, point: FVector) -> bool {
        self.signed_distance(point) <= 0.
    }

    /// Compute the local axis-aligned bounds enclosing the capsule.
    pub fn aabb(&self) -> FAABB3 {
        FAABB3::new(
            [-self.radius, -self.radius, -self.half_height],
            [self.radius, self.radius, self.half_height],
        )
    }

    /// Compute the enclosed volume of the capsule.
    pub fn volume(&self) -> f64 {
        let axis = self.axis_half_length();
        std::f64::consts::PI * self.radius * self.radius * (2. * axis)
            + 4. / 3. * std::f64::consts::PI * self.radius.powi(3)
    }

    /// Compute the diagonal inertia tensor of a solid capsule around its center.
    pub fn inertia_tensor(&self, mass: f64) -> [[f64; 3]; 3] {
        let radius = self.radius;
        let axis = self.axis_half_length();
        let cylinder_length = 2. * axis;
        let cylinder_volume = std::f64::consts::PI * radius * radius * cylinder_length;
        let sphere_volume = 4. / 3. * std::f64::consts::PI * radius.powi(3);
        let total_volume = cylinder_volume + sphere_volume;
        if !total_volume.is_finite() || total_volume <= f64::EPSILON {
            return [[0.; 3]; 3];
        }
        let density = mass / total_volume;
        let cylinder_mass = density * cylinder_volume;
        let hemisphere_mass = density * sphere_volume * 0.5;
        let cylinder_xx =
            cylinder_mass * (3. * radius * radius + cylinder_length * cylinder_length) / 12.;
        let cylinder_zz = cylinder_mass * radius * radius * 0.5;
        let hemisphere_local = 0.4 * hemisphere_mass * radius * radius;
        let hemisphere_shift = hemisphere_mass * axis * axis;
        let xx = cylinder_xx + 2. * (hemisphere_local + hemisphere_shift);
        let zz = cylinder_zz + 2. * hemisphere_local;
        [[xx, 0., 0.], [0., xx, 0.], [0., 0., zz]]
    }
}
