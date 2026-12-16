use std::f32::consts::TAU;

/// Primitive shape modes matching UE `ENSM_ShapePrimitive`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENSMShapePrimitive {
    Box,
    Cylinder,
    Plane,
    Ring,
    #[default]
    Sphere,
}

/// Surface shell expansion placement matching UE `ENSM_SurfaceExpansionMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENSMSurfaceExpansionMode {
    Inner,
    #[default]
    Centered,
    Outside,
}

/// Half-space axis mask controlling sphere spawn octants (`FNiagaraStatelessShapeAxisMask`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FNiagaraStatelessShapeAxisMask {
    pub mask: u8,
}

impl Default for FNiagaraStatelessShapeAxisMask {
    /// Enable all six half-spaces (`+X, -X, +Y, -Y, +Z, -Z`).
    fn default() -> Self {
        Self {
            mask: Self::ALL_AXES,
        }
    }
}

impl FNiagaraStatelessShapeAxisMask {
    pub const ALL_AXES: u8 = 0x3F;
    pub const POS_X: u8 = 1 << 0;
    pub const NEG_X: u8 = 1 << 1;
    pub const POS_Y: u8 = 1 << 2;
    pub const NEG_Y: u8 = 1 << 3;
    pub const POS_Z: u8 = 1 << 4;
    pub const NEG_Z: u8 = 1 << 5;

    /// Apply half-space sign constraints or flattening to one coordinate axis.
    pub fn apply_axis(self, val: f32, pos_bit: u8, neg_bit: u8) -> f32 {
        let has_pos = (self.mask & pos_bit) != 0;
        let has_neg = (self.mask & neg_bit) != 0;
        match (has_pos, has_neg) {
            (true, true) => val,
            (true, false) => val.abs(),
            (false, true) => -val.abs(),
            (false, false) => 0.0,
        }
    }
}

/// Stateless shape-location spawn module matching `UNiagaraStatelessModule_ShapeLocation`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraStatelessModuleShapeLocation {
    pub shape_primitive: ENSMShapePrimitive,
    pub box_size: [f32; 3],
    pub b_box_surface_only: bool,
    pub box_surface_expansion: ENSMSurfaceExpansionMode,
    pub box_surface_thickness: f32,
    pub plane_size: [f32; 2],
    pub b_plane_edges_only: bool,
    pub cylinder_height: f32,
    pub cylinder_radius: f32,
    pub cylinder_height_midpoint: f32,
    pub b_cylinder_surface_only: bool,
    pub ring_radius: f32,
    pub disc_coverage: f32,
    pub ring_u_distribution: f32,
    pub sphere_radius: [f32; 2],
    pub sphere_axes: FNiagaraStatelessShapeAxisMask,
    pub shape_scale: [f32; 3],
    pub transform_offset: [f32; 3],
}

impl Default for UNiagaraStatelessModuleShapeLocation {
    /// Construct a default stateless sphere shape module matching UE constructor defaults.
    fn default() -> Self {
        Self {
            shape_primitive: ENSMShapePrimitive::Sphere,
            box_size: [100.0, 100.0, 100.0],
            b_box_surface_only: false,
            box_surface_expansion: ENSMSurfaceExpansionMode::Centered,
            box_surface_thickness: 0.0,
            plane_size: [100.0, 100.0],
            b_plane_edges_only: false,
            cylinder_height: 100.0,
            cylinder_radius: 100.0,
            cylinder_height_midpoint: 0.5,
            b_cylinder_surface_only: false,
            ring_radius: 100.0,
            disc_coverage: 0.0,
            ring_u_distribution: 0.0,
            sphere_radius: [0.0, 100.0],
            sphere_axes: FNiagaraStatelessShapeAxisMask::default(),
            shape_scale: [1.0, 1.0, 1.0],
            transform_offset: [0.0, 0.0, 0.0],
        }
    }
}

impl UNiagaraStatelessModuleShapeLocation {
    /// Sample one spawn position given three uniform random draws `u` in `[0, 1]`.
    pub fn sample_position(&self, u: [f32; 3]) -> [f32; 3] {
        let local = match self.shape_primitive {
            ENSMShapePrimitive::Box => self.sample_box(u),
            ENSMShapePrimitive::Plane => self.sample_plane(u),
            ENSMShapePrimitive::Cylinder => self.sample_cylinder(u),
            ENSMShapePrimitive::Ring => self.sample_ring(u),
            ENSMShapePrimitive::Sphere => self.sample_sphere(u),
        };
        [
            local[0] * self.shape_scale[0] + self.transform_offset[0],
            local[1] * self.shape_scale[1] + self.transform_offset[1],
            local[2] * self.shape_scale[2] + self.transform_offset[2],
        ]
    }

    /// Sample inside a box or on its expanded surface shell.
    fn sample_box(&self, u: [f32; 3]) -> [f32; 3] {
        let half = [
            self.box_size[0] * 0.5,
            self.box_size[1] * 0.5,
            self.box_size[2] * 0.5,
        ];
        if !self.b_box_surface_only {
            return [
                (u[0] * 2.0 - 1.0) * half[0],
                (u[1] * 2.0 - 1.0) * half[1],
                (u[2] * 2.0 - 1.0) * half[2],
            ];
        }
        let expand = match self.box_surface_expansion {
            ENSMSurfaceExpansionMode::Inner => -self.box_surface_thickness * 0.5,
            ENSMSurfaceExpansionMode::Centered => 0.0,
            ENSMSurfaceExpansionMode::Outside => self.box_surface_thickness * 0.5,
        };
        let face = ((u[0] * 6.0).floor() as usize).min(5);
        let a = u[1] * 2.0 - 1.0;
        let b = u[2] * 2.0 - 1.0;
        match face {
            0 => [half[0] + expand, a * half[1], b * half[2]],
            1 => [-(half[0] + expand), a * half[1], b * half[2]],
            2 => [a * half[0], half[1] + expand, b * half[2]],
            3 => [a * half[0], -(half[1] + expand), b * half[2]],
            4 => [a * half[0], b * half[1], half[2] + expand],
            _ => [a * half[0], b * half[1], -(half[2] + expand)],
        }
    }

    /// Sample on an XY plane or along its four perimeter edges.
    fn sample_plane(&self, u: [f32; 3]) -> [f32; 3] {
        let hx = self.plane_size[0] * 0.5;
        let hy = self.plane_size[1] * 0.5;
        if !self.b_plane_edges_only {
            return [(u[0] * 2.0 - 1.0) * hx, (u[1] * 2.0 - 1.0) * hy, 0.0];
        }
        let edge = ((u[0] * 4.0).floor() as usize).min(3);
        let t = u[1] * 2.0 - 1.0;
        match edge {
            0 => [hx, t * hy, 0.0],
            1 => [-hx, t * hy, 0.0],
            2 => [t * hx, hy, 0.0],
            _ => [t * hx, -hy, 0.0],
        }
    }

    /// Sample inside or on the curved wall of a Z-aligned cylinder.
    fn sample_cylinder(&self, u: [f32; 3]) -> [f32; 3] {
        let angle = u[0] * TAU;
        let radius = if self.b_cylinder_surface_only {
            self.cylinder_radius
        } else {
            self.cylinder_radius * u[1].clamp(0.0, 1.0).sqrt()
        };
        let z = (u[2] - self.cylinder_height_midpoint) * self.cylinder_height;
        [radius * angle.cos(), radius * angle.sin(), z]
    }

    /// Sample on a ring or annular disc in the XY plane honoring `disc_coverage`.
    fn sample_ring(&self, u: [f32; 3]) -> [f32; 3] {
        let angle = u[0] * TAU;
        let coverage = self.disc_coverage.clamp(0.0, 1.0);
        let r_min = self.ring_radius * (1.0 - coverage);
        let r_max = self.ring_radius;
        let r_sq = r_min * r_min + (r_max * r_max - r_min * r_min) * u[1].clamp(0.0, 1.0);
        let radius = r_sq.max(0.0).sqrt();
        [radius * angle.cos(), radius * angle.sin(), 0.0]
    }

    /// Sample inside a spherical shell applying `sphere_axes` half-space constraints.
    fn sample_sphere(&self, u: [f32; 3]) -> [f32; 3] {
        let cos_theta = u[0] * 2.0 - 1.0;
        let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
        let phi = u[1] * TAU;
        let mut dir = [
            self.sphere_axes.apply_axis(
                sin_theta * phi.cos(),
                FNiagaraStatelessShapeAxisMask::POS_X,
                FNiagaraStatelessShapeAxisMask::NEG_X,
            ),
            self.sphere_axes.apply_axis(
                sin_theta * phi.sin(),
                FNiagaraStatelessShapeAxisMask::POS_Y,
                FNiagaraStatelessShapeAxisMask::NEG_Y,
            ),
            self.sphere_axes.apply_axis(
                cos_theta,
                FNiagaraStatelessShapeAxisMask::POS_Z,
                FNiagaraStatelessShapeAxisMask::NEG_Z,
            ),
        ];
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if len > 1e-6 {
            dir = [dir[0] / len, dir[1] / len, dir[2] / len];
        }
        let r_lo = self.sphere_radius[0].min(self.sphere_radius[1]).max(0.0);
        let r_hi = self.sphere_radius[0].max(self.sphere_radius[1]).max(r_lo);
        let r3 = r_lo.powi(3) + (r_hi.powi(3) - r_lo.powi(3)) * u[2].clamp(0.0, 1.0);
        let radius = r3.cbrt();
        [dir[0] * radius, dir[1] * radius, dir[2] * radius]
    }
}
