use crate::rig_vm_draw_container::FRigVMDrawContainer;
use crate::rig_vm_draw_instruction::{
    ERigVMDepthPriority, ERigVMDrawPrimitive, FRigVMDrawInstruction,
};
use crate::rig_vm_variant::FRigVMLinearColor;
use std::f64::consts::TAU;
use ue_core::transform::{FQuat, FTransform};

/// Normalize the quaternion rotation component of a transform if unnormalized.
fn normalize_transform_rotation(mut xform: FTransform) -> FTransform {
    let [x, y, z, w] = xform.rotation.0;
    let len_sq = x * x + y * y + z * z + w * w;
    if (len_sq - 1.0).abs() > 1e-4 {
        if len_sq > 1e-12 {
            let inv = 1.0 / len_sq.sqrt();
            xform.rotation = FQuat([x * inv, y * inv, z * inv, w * inv]);
        } else {
            xform.rotation = FQuat([0.0, 0.0, 0.0, 1.0]);
        }
    }
    xform
}

/// Transform a local 3D point by a RigVM transform (scale, rotate, translate).
fn transform_point(xform: &FTransform, p: [f64; 3]) -> [f64; 3] {
    let sp = [
        p[0] * xform.scale[0],
        p[1] * xform.scale[1],
        p[2] * xform.scale[2],
    ];
    let [qx, qy, qz, qw] = xform.rotation.0;
    let tx = 2.0 * (qy * sp[2] - qz * sp[1]);
    let ty = 2.0 * (qz * sp[0] - qx * sp[2]);
    let tz = 2.0 * (qx * sp[1] - qy * sp[0]);
    [
        sp[0] + qw * tx + (qy * tz - qz * ty) + xform.translation[0],
        sp[1] + qw * ty + (qz * tx - qx * tz) + xform.translation[1],
        sp[2] + qw * tz + (qx * ty - qy * tx) + xform.translation[2],
    ]
}

/// Debug primitive builder wrapping FRigVMDrawContainer matching UE 6 FRigVMDrawInterface.
#[derive(Debug, Clone)]
pub struct FRigVMDrawInterface {
    pub container: FRigVMDrawContainer,
    pub enabled: bool,
}

impl Default for FRigVMDrawInterface {
    /// Construct an enabled draw interface.
    fn default() -> Self {
        Self {
            container: FRigVMDrawContainer::new(),
            enabled: true,
        }
    }
}

impl FRigVMDrawInterface {
    /// Return true when debug drawing is active.
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Push a prebuilt draw instruction if enabled.
    pub fn draw_instruction(&mut self, instruction: FRigVMDrawInstruction) {
        if self.is_enabled() {
            self.container.instructions.push(instruction);
        }
    }

    /// Emit a 2D canvas text instruction anchored at position.
    pub fn draw_text(
        &mut self,
        world_offset: FTransform,
        position: [f64; 3],
        text: &str,
        color: FRigVMLinearColor,
        font_scale: f32,
        lifetime: f32,
    ) {
        if !self.is_enabled() || text.is_empty() {
            return;
        }
        let mut inst = FRigVMDrawInstruction::new(
            ERigVMDrawPrimitive::Text,
            color,
            0.0,
            normalize_transform_rotation(world_offset),
            ERigVMDepthPriority::Foreground,
            lifetime,
        );
        inst.positions.push(position);
        inst.text = text.to_string();
        inst.font_scale = font_scale;
        self.container.instructions.push(inst);
    }

    /// Emit a single debug point instruction.
    pub fn draw_point(
        &mut self,
        world_offset: FTransform,
        position: [f64; 3],
        size: f32,
        color: FRigVMLinearColor,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        self.draw_points(
            world_offset,
            &[position],
            size,
            color,
            depth_priority,
            lifetime,
        );
    }

    /// Emit a point cloud instruction.
    pub fn draw_points(
        &mut self,
        world_offset: FTransform,
        points: &[[f64; 3]],
        size: f32,
        color: FRigVMLinearColor,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let mut inst = FRigVMDrawInstruction::new(
            ERigVMDrawPrimitive::Points,
            color,
            size,
            normalize_transform_rotation(world_offset),
            depth_priority,
            lifetime,
        );
        inst.positions.extend_from_slice(points);
        self.container.instructions.push(inst);
    }

    /// Emit a single debug line segment instruction.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line(
        &mut self,
        world_offset: FTransform,
        line_start: [f64; 3],
        line_end: [f64; 3],
        color: FRigVMLinearColor,
        thickness: f32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        self.draw_lines(
            world_offset,
            &[line_start, line_end],
            color,
            thickness,
            depth_priority,
            lifetime,
        );
    }

    /// Emit a paired line-list instruction.
    pub fn draw_lines(
        &mut self,
        world_offset: FTransform,
        positions: &[[f64; 3]],
        color: FRigVMLinearColor,
        thickness: f32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let mut inst = FRigVMDrawInstruction::new(
            ERigVMDrawPrimitive::Lines,
            color,
            thickness,
            normalize_transform_rotation(world_offset),
            depth_priority,
            lifetime,
        );
        inst.positions.extend_from_slice(positions);
        self.container.instructions.push(inst);
    }

    /// Emit a connected polyline strip instruction.
    pub fn draw_line_strip(
        &mut self,
        world_offset: FTransform,
        positions: &[[f64; 3]],
        color: FRigVMLinearColor,
        thickness: f32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let mut inst = FRigVMDrawInstruction::new(
            ERigVMDrawPrimitive::LineStrip,
            color,
            thickness,
            normalize_transform_rotation(world_offset),
            depth_priority,
            lifetime,
        );
        inst.positions.extend_from_slice(positions);
        self.container.instructions.push(inst);
    }

    /// Emit the 12 edges (24 endpoints) of a unit cube matching UE 6 DrawBox.
    pub fn draw_box(
        &mut self,
        world_offset: FTransform,
        transform: FTransform,
        color: FRigVMLinearColor,
        thickness: f32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let norm_world = normalize_transform_rotation(world_offset);
        let norm_local = normalize_transform_rotation(transform);
        let draw_transform = norm_world.child(norm_local, [false; 3]);
        let mut inst = FRigVMDrawInstruction::new(
            ERigVMDrawPrimitive::Lines,
            color,
            thickness,
            draw_transform,
            depth_priority,
            lifetime,
        );
        let edges = [
            [0.5, 0.5, 0.5],
            [0.5, -0.5, 0.5],
            [0.5, -0.5, 0.5],
            [-0.5, -0.5, 0.5],
            [-0.5, -0.5, 0.5],
            [-0.5, 0.5, 0.5],
            [-0.5, 0.5, 0.5],
            [0.5, 0.5, 0.5],
            [0.5, 0.5, -0.5],
            [0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [-0.5, -0.5, -0.5],
            [-0.5, -0.5, -0.5],
            [-0.5, 0.5, -0.5],
            [-0.5, 0.5, -0.5],
            [0.5, 0.5, -0.5],
            [0.5, 0.5, 0.5],
            [0.5, 0.5, -0.5],
            [0.5, -0.5, 0.5],
            [0.5, -0.5, -0.5],
            [-0.5, -0.5, 0.5],
            [-0.5, -0.5, -0.5],
            [-0.5, 0.5, 0.5],
            [-0.5, 0.5, -0.5],
        ];
        inst.positions.extend_from_slice(&edges);
        self.container.instructions.push(inst);
    }

    /// Emit RGB coordinate axes for a single transform matching UE 6 DrawAxes.
    pub fn draw_axes(
        &mut self,
        world_offset: FTransform,
        transform: FTransform,
        size: f32,
        thickness: f32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let norm = normalize_transform_rotation(transform);
        let origin = norm.translation;
        let s = f64::from(size);
        self.draw_line(
            world_offset,
            origin,
            transform_point(&norm, [s, 0.0, 0.0]),
            FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness,
            depth_priority,
            lifetime,
        );
        self.draw_line(
            world_offset,
            origin,
            transform_point(&norm, [0.0, s, 0.0]),
            FRigVMLinearColor::new(0.0, 1.0, 0.0, 1.0),
            thickness,
            depth_priority,
            lifetime,
        );
        self.draw_line(
            world_offset,
            origin,
            transform_point(&norm, [0.0, 0.0, s]),
            FRigVMLinearColor::new(0.0, 0.0, 1.0, 1.0),
            thickness,
            depth_priority,
            lifetime,
        );
    }

    /// Emit a closed XY rectangle centered at transform.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_rectangle(
        &mut self,
        world_offset: FTransform,
        transform: FTransform,
        size: f32,
        color: FRigVMLinearColor,
        thickness: f32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let norm = normalize_transform_rotation(transform);
        let half = 0.5 * f64::from(size);
        let pts = [
            transform_point(&norm, [-half, -half, 0.0]),
            transform_point(&norm, [half, -half, 0.0]),
            transform_point(&norm, [half, half, 0.0]),
            transform_point(&norm, [-half, half, 0.0]),
            transform_point(&norm, [-half, -half, 0.0]),
        ];
        self.draw_line_strip(
            world_offset,
            &pts,
            color,
            thickness,
            depth_priority,
            lifetime,
        );
    }

    /// Emit a circular arc in the XY plane between minimum_angle and maximum_angle (radians).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_arc(
        &mut self,
        world_offset: FTransform,
        transform: FTransform,
        radius: f32,
        minimum_angle: f32,
        maximum_angle: f32,
        color: FRigVMLinearColor,
        thickness: f32,
        detail: i32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let segments = detail.max(2) as usize;
        let norm = normalize_transform_rotation(transform);
        let r = f64::from(radius);
        let min_a = f64::from(minimum_angle);
        let max_a = f64::from(maximum_angle);
        let mut pts = Vec::with_capacity(segments + 1);
        for i in 0..=segments {
            let t = i as f64 / segments as f64;
            let angle = min_a + (max_a - min_a) * t;
            pts.push(transform_point(
                &norm,
                [r * angle.cos(), r * angle.sin(), 0.0],
            ));
        }
        self.draw_line_strip(
            world_offset,
            &pts,
            color,
            thickness,
            depth_priority,
            lifetime,
        );
    }

    /// Emit a full 360-degree circle in the XY plane.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_circle(
        &mut self,
        world_offset: FTransform,
        transform: FTransform,
        radius: f32,
        color: FRigVMLinearColor,
        thickness: f32,
        detail: i32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        self.draw_arc(
            world_offset,
            transform,
            radius,
            0.0,
            TAU as f32,
            color,
            thickness,
            detail,
            depth_priority,
            lifetime,
        );
    }

    /// Emit a wireframe sphere composed of three orthogonal circles.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_sphere(
        &mut self,
        world_offset: FTransform,
        transform: FTransform,
        radius: f32,
        color: FRigVMLinearColor,
        thickness: f32,
        detail: i32,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) {
        if !self.is_enabled() {
            return;
        }
        let norm = normalize_transform_rotation(transform);
        let r = f64::from(radius);
        let segments = detail.max(4) as usize;
        for plane in 0..3 {
            let mut pts = Vec::with_capacity(segments + 1);
            for i in 0..=segments {
                let a = TAU * (i as f64) / (segments as f64);
                let (c, s) = (r * a.cos(), r * a.sin());
                let local = match plane {
                    0 => [c, s, 0.0],
                    1 => [c, 0.0, s],
                    _ => [0.0, c, s],
                };
                pts.push(transform_point(&norm, local));
            }
            self.draw_line_strip(
                world_offset,
                &pts,
                color,
                thickness,
                depth_priority,
                lifetime,
            );
        }
    }
}
