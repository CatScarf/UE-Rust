use crate::niagara_stateless_common::ENiagaraCoordinateSpace;
use std::f32::consts::PI;
use ue_core::transform::{FQuat, FTransform};

/// Unreal LWC render tile size constant matching `UE_LWC_RENDER_TILE_SIZE` (2^21).
pub const UE_LWC_RENDER_TILE_SIZE: f64 = 2_097_152.0;

/// Batched wireframe debug line matching `FBatchedLine`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FBatchedDebugLine {
    pub start: [f64; 3],
    pub end: [f64; 3],
    pub color: [u8; 4],
}

/// Stateless editor debug draw context matching UE `FNiagaraStatelessDrawDebugContext`.
#[derive(Clone, Debug)]
pub struct FNiagaraStatelessDrawDebugContext {
    pub local_to_world: FTransform,
    pub lwc_tile_offset: [f64; 3],
    pub apply_local_to_world: [bool; 3],
    pub lines: Vec<FBatchedDebugLine>,
}

impl FNiagaraStatelessDrawDebugContext {
    /// Construct a debug draw context with space-transform flags and LWC tile offset.
    pub fn new(local_to_world: FTransform, is_local_space: bool) -> Self {
        let mut apply = [false; 3];
        apply[ENiagaraCoordinateSpace::Simulation as usize] = is_local_space;
        apply[ENiagaraCoordinateSpace::World as usize] = false;
        apply[ENiagaraCoordinateSpace::Local as usize] = true;

        let tile = [
            (local_to_world.translation[0] / UE_LWC_RENDER_TILE_SIZE).floor()
                * UE_LWC_RENDER_TILE_SIZE,
            (local_to_world.translation[1] / UE_LWC_RENDER_TILE_SIZE).floor()
                * UE_LWC_RENDER_TILE_SIZE,
            (local_to_world.translation[2] / UE_LWC_RENDER_TILE_SIZE).floor()
                * UE_LWC_RENDER_TILE_SIZE,
        ];
        Self {
            local_to_world,
            lwc_tile_offset: tile,
            apply_local_to_world: apply,
            lines: Vec::new(),
        }
    }

    /// Emit a debug arrow segment when direction length exceeds `1e-8` (`DrawArrow`).
    pub fn draw_arrow(
        &mut self,
        origin: [f64; 3],
        direction_with_length: [f64; 3],
        color: [u8; 4],
    ) {
        let len_sq = direction_with_length[0] * direction_with_length[0]
            + direction_with_length[1] * direction_with_length[1]
            + direction_with_length[2] * direction_with_length[2];
        if len_sq.sqrt() > 1.0e-8 {
            self.lines.push(FBatchedDebugLine {
                start: origin,
                end: add3(origin, direction_with_length),
                color,
            });
        }
    }

    /// Emit a 12-segment wireframe cylinder (36 lines) matching `DrawCylinder`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_cylinder(
        &mut self,
        center: [f64; 3],
        rotation: FQuat,
        scale: [f64; 3],
        cylinder_height: f32,
        cylinder_radius: f32,
        cylinder_height_midpoint: f32,
        color: [u8; 4],
    ) {
        const NUM_SEGMENTS: usize = 12;
        let angle_step = 2.0 * PI / (NUM_SEGMENTS as f32);
        let axis_x = mul_scalar(
            rotation.rotate([1.0, 0.0, 0.0]),
            scale[0] * f64::from(cylinder_radius),
        );
        let axis_y = mul_scalar(
            rotation.rotate([0.0, 1.0, 0.0]),
            scale[1] * f64::from(cylinder_radius),
        );
        let axis_z = mul_scalar(rotation.rotate([0.0, 0.0, 1.0]), scale[2]);

        let offset = -f64::from(cylinder_height_midpoint) * f64::from(cylinder_height);
        let start = add3(center, mul_scalar(axis_z, offset));
        let end = add3(
            center,
            mul_scalar(axis_z, offset + f64::from(cylinder_height)),
        );

        let mut angle = 0.0f32;
        for _ in 0..NUM_SEGMENTS {
            let off1 = add3(
                mul_scalar(axis_x, f64::from(angle.cos())),
                mul_scalar(axis_y, f64::from(angle.sin())),
            );
            angle += angle_step;
            let off2 = add3(
                mul_scalar(axis_x, f64::from(angle.cos())),
                mul_scalar(axis_y, f64::from(angle.sin())),
            );
            self.lines.push(FBatchedDebugLine {
                start: add3(start, off1),
                end: add3(start, off2),
                color,
            });
            self.lines.push(FBatchedDebugLine {
                start: add3(start, off1),
                end: add3(end, off1),
                color,
            });
            self.lines.push(FBatchedDebugLine {
                start: add3(end, off1),
                end: add3(end, off2),
                color,
            });
        }
    }

    /// Emit a 16-segment wireframe circle matching `DrawCircle`.
    pub fn draw_circle(
        &mut self,
        center: [f64; 3],
        rotation: FQuat,
        scale: [f64; 3],
        radius: f32,
        color: [u8; 4],
    ) {
        const SEGMENTS: usize = 16;
        let angle_step = 2.0 * PI / (SEGMENTS as f32);
        let axis_x = mul_scalar(rotation.rotate([1.0, 0.0, 0.0]), scale[0]);
        let axis_y = mul_scalar(rotation.rotate([0.0, 1.0, 0.0]), scale[1]);
        let mut angle = 0.0f32;
        for _ in 0..SEGMENTS {
            let v1 = add3(
                center,
                mul_scalar(
                    add3(
                        mul_scalar(axis_x, f64::from(angle.cos())),
                        mul_scalar(axis_y, f64::from(angle.sin())),
                    ),
                    f64::from(radius),
                ),
            );
            angle += angle_step;
            let v2 = add3(
                center,
                mul_scalar(
                    add3(
                        mul_scalar(axis_x, f64::from(angle.cos())),
                        mul_scalar(axis_y, f64::from(angle.sin())),
                    ),
                    f64::from(radius),
                ),
            );
            self.lines.push(FBatchedDebugLine {
                start: v1,
                end: v2,
                color,
            });
        }
    }

    /// Emit a 16-segment ring with optional end caps when `distribution != 0` matching `DrawRing`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_ring(
        &mut self,
        center: [f64; 3],
        rotation: FQuat,
        scale: [f64; 3],
        inner_radius: f32,
        outer_radius: f32,
        distribution: f32,
        color: [u8; 4],
    ) {
        const NUM_SEGMENTS: usize = 16;
        let angle_step = -2.0 * PI * (1.0 - distribution).clamp(0.0, 1.0) / (NUM_SEGMENTS as f32);
        let axis_x = mul_scalar(rotation.rotate([1.0, 0.0, 0.0]), scale[0]);
        let axis_y = mul_scalar(rotation.rotate([0.0, 1.0, 0.0]), scale[1]);
        let draw_caps = distribution.abs() > 1.0e-4;

        for i in 0..NUM_SEGMENTS {
            let a0 = angle_step * (i as f32);
            let a1 = angle_step * ((i + 1) as f32);
            let curr = add3(
                mul_scalar(axis_x, f64::from(a0.cos())),
                mul_scalar(axis_y, f64::from(a0.sin())),
            );
            let next = add3(
                mul_scalar(axis_x, f64::from(a1.cos())),
                mul_scalar(axis_y, f64::from(a1.sin())),
            );
            let curr_inner = add3(center, mul_scalar(curr, f64::from(inner_radius)));
            let next_inner = add3(center, mul_scalar(next, f64::from(inner_radius)));
            let curr_outer = add3(center, mul_scalar(curr, f64::from(outer_radius)));
            let next_outer = add3(center, mul_scalar(next, f64::from(outer_radius)));
            if draw_caps && i == 0 {
                self.lines.push(FBatchedDebugLine {
                    start: curr_inner,
                    end: curr_outer,
                    color,
                });
            }
            if draw_caps && i == NUM_SEGMENTS - 1 {
                self.lines.push(FBatchedDebugLine {
                    start: next_inner,
                    end: next_outer,
                    color,
                });
            }
            self.lines.push(FBatchedDebugLine {
                start: curr_inner,
                end: next_inner,
                color,
            });
            self.lines.push(FBatchedDebugLine {
                start: curr_outer,
                end: next_outer,
                color,
            });
        }
    }

    /// Emit a wireframe sphere or axis-masked hemisphere/marker matching `DrawSphere`.
    pub fn draw_sphere(
        &mut self,
        center: [f64; 3],
        rotation: FQuat,
        scale: [f64; 3],
        radius: f32,
        axis_mask: u32,
        color: [u8; 4],
    ) {
        const NUM_SEGMENTS: usize = 16;
        let axis_x = mul_scalar(rotation.rotate([1.0, 0.0, 0.0]), scale[0]);
        let axis_y = mul_scalar(rotation.rotate([0.0, 1.0, 0.0]), scale[1]);
        let axis_z = mul_scalar(rotation.rotate([0.0, 0.0, 1.0]), scale[2]);
        let world_axes = [axis_x, axis_y, axis_z];
        let axis_pos = [
            (axis_mask & 0x01) != 0,
            (axis_mask & 0x04) != 0,
            (axis_mask & 0x10) != 0,
        ];
        let axis_neg = [
            (axis_mask & 0x02) != 0,
            (axis_mask & 0x08) != 0,
            (axis_mask & 0x20) != 0,
        ];

        let kept_axes: usize = (0..3)
            .map(|a| usize::from(axis_pos[a] || axis_neg[a]))
            .sum();
        if kept_axes < 2 {
            let marker_size = f64::from((radius * 0.1).max(1.0));
            let mut add_marker = |pos: [f64; 3]| {
                for &axis in &world_axes {
                    self.lines.push(FBatchedDebugLine {
                        start: sub3(pos, mul_scalar(axis, marker_size)),
                        end: add3(pos, mul_scalar(axis, marker_size)),
                        color,
                    });
                }
            };
            if kept_axes == 0 {
                add_marker(center);
            }
            for a in 0..3 {
                if axis_pos[a] {
                    add_marker(add3(center, mul_scalar(world_axes[a], f64::from(radius))));
                }
                if axis_neg[a] {
                    add_marker(sub3(center, mul_scalar(world_axes[a], f64::from(radius))));
                }
            }
            return;
        }

        let is_allowed = |u: [f64; 3]| -> bool {
            const TOL: f64 = 1.0e-4;
            for a in 0..3 {
                if (u[a] > TOL && !axis_pos[a]) || (u[a] < -TOL && !axis_neg[a]) {
                    return false;
                }
            }
            true
        };
        let to_world = |u: [f64; 3]| -> [f64; 3] {
            let r = f64::from(radius);
            add3(
                center,
                add3(
                    mul_scalar(axis_x, u[0] * r),
                    add3(mul_scalar(axis_y, u[1] * r), mul_scalar(axis_z, u[2] * r)),
                ),
            )
        };

        let angle_inc = 2.0 * PI / (NUM_SEGMENTS as f32);
        let mut lat = angle_inc;
        let mut sin_y1 = 0.0f32;
        let mut cos_y1 = 1.0f32;
        for _ in 0..(NUM_SEGMENTS / 2) {
            let sin_y2 = lat.sin();
            let cos_y2 = lat.cos();
            let mut v1 = [f64::from(sin_y1), 0.0, f64::from(cos_y1)];
            let mut v3 = [f64::from(sin_y2), 0.0, f64::from(cos_y2)];
            let mut lon = angle_inc;
            for _ in 0..NUM_SEGMENTS {
                let sin_x = lon.sin();
                let cos_x = lon.cos();
                let v2 = [
                    f64::from(cos_x * sin_y1),
                    f64::from(sin_x * sin_y1),
                    f64::from(cos_y1),
                ];
                let v4 = [
                    f64::from(cos_x * sin_y2),
                    f64::from(sin_x * sin_y2),
                    f64::from(cos_y2),
                ];
                if is_allowed(v1) && is_allowed(v2) {
                    self.lines.push(FBatchedDebugLine {
                        start: to_world(v1),
                        end: to_world(v2),
                        color,
                    });
                }
                if is_allowed(v1) && is_allowed(v3) {
                    self.lines.push(FBatchedDebugLine {
                        start: to_world(v1),
                        end: to_world(v3),
                        color,
                    });
                }
                v1 = v2;
                v3 = v4;
                lon += angle_inc;
            }
            sin_y1 = sin_y2;
            cos_y1 = cos_y2;
            lat += angle_inc;
        }
    }

    /// Transform a rotation from `source_space` into world space (`TransformRotation`).
    pub fn transform_rotation(
        &self,
        source_space: ENiagaraCoordinateSpace,
        rotation: FQuat,
    ) -> FQuat {
        if self.apply_local_to_world[source_space as usize] {
            self.local_to_world.rotation.compose(rotation)
        } else {
            rotation
        }
    }

    /// Transform a position from `source_space` into world space adding LWC tile offset (`TransformPosition`).
    pub fn transform_position(
        &self,
        source_space: ENiagaraCoordinateSpace,
        position: [f32; 3],
    ) -> [f64; 3] {
        let p = [
            f64::from(position[0]),
            f64::from(position[1]),
            f64::from(position[2]),
        ];
        if self.apply_local_to_world[source_space as usize] {
            self.local_to_world.position(p)
        } else {
            add3(p, self.lwc_tile_offset)
        }
    }

    /// Transform a scaled vector from `source_space` into world space (`TransformVector`).
    pub fn transform_vector(
        &self,
        source_space: ENiagaraCoordinateSpace,
        vector: [f32; 3],
    ) -> [f64; 3] {
        let v = [
            f64::from(vector[0]),
            f64::from(vector[1]),
            f64::from(vector[2]),
        ];
        if self.apply_local_to_world[source_space as usize] {
            self.local_to_world.rotation.rotate([
                v[0] * self.local_to_world.scale[0],
                v[1] * self.local_to_world.scale[1],
                v[2] * self.local_to_world.scale[2],
            ])
        } else {
            v
        }
    }

    /// Transform an unscaled direction from `source_space` into world space (`TransformVectorNoScale`).
    pub fn transform_vector_no_scale(
        &self,
        source_space: ENiagaraCoordinateSpace,
        vector: [f32; 3],
    ) -> [f64; 3] {
        let v = [
            f64::from(vector[0]),
            f64::from(vector[1]),
            f64::from(vector[2]),
        ];
        if self.apply_local_to_world[source_space as usize] {
            self.local_to_world.rotation.rotate(v)
        } else {
            v
        }
    }
}

/// Add two 3D vectors.
fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Subtract two 3D vectors.
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Multiply a 3D vector by a scalar.
fn mul_scalar(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
