use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FQuat;

/// Visual logger shape payload emitted by RigVM VisualLog functions.
#[derive(Debug, Clone, PartialEq)]
pub enum ERigVMVisualLogShape {
    Text,
    Location {
        location: [f64; 3],
        radius: u16,
    },
    WorldText {
        location: [f64; 3],
    },
    Sphere {
        center: [f64; 3],
        radius: f32,
        wireframe: bool,
    },
    Cone {
        origin: [f64; 3],
        direction: [f64; 3],
        length: f32,
        angle: f32,
        wireframe: bool,
    },
    Cylinder {
        start: [f64; 3],
        end: [f64; 3],
        radius: f32,
        wireframe: bool,
    },
    Capsule {
        base: [f64; 3],
        half_height: f32,
        radius: f32,
        rotation: FQuat,
        wireframe: bool,
    },
    Box {
        min: [f64; 3],
        max: [f64; 3],
        wireframe: bool,
    },
    Arrow {
        start: [f64; 3],
        end: [f64; 3],
        arrow_head_size: u16,
    },
    Circle {
        center: [f64; 3],
        up_axis: [f64; 3],
        radius: f32,
        thickness: u16,
        wireframe: bool,
    },
    Segment {
        start: [f64; 3],
        end: [f64; 3],
        thickness: u16,
    },
}

/// Recorded visual log entry matching UE 6 RigVMFunction_VisualLog calls.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMVisualLogEntry {
    pub category: String,
    pub text: String,
    pub color: FRigVMLinearColor,
    pub shape: ERigVMVisualLogShape,
}

/// In-memory sink capturing RigVM visual logger emissions.
#[derive(Debug, Default, Clone)]
pub struct FRigVMVisualLogSink {
    pub entries: Vec<FRigVMVisualLogEntry>,
}

impl FRigVMVisualLogSink {
    /// Record a categorized text entry matching FRigVMFunction_VisualLogText.
    pub fn log_text(&mut self, category: &str, text: &str) {
        self.entries.push(FRigVMVisualLogEntry {
            category: category.to_string(),
            text: text.to_string(),
            color: FRigVMLinearColor::WHITE,
            shape: ERigVMVisualLogShape::Text,
        });
    }

    /// Record a sphere shape matching FRigVMFunction_VisualLogSphere.
    pub fn log_sphere(
        &mut self,
        category: &str,
        text: &str,
        center: [f64; 3],
        radius: f32,
        color: FRigVMLinearColor,
        wireframe: bool,
    ) {
        self.entries.push(FRigVMVisualLogEntry {
            category: category.to_string(),
            text: text.to_string(),
            color,
            shape: ERigVMVisualLogShape::Sphere {
                center,
                radius,
                wireframe,
            },
        });
    }

    /// Record a line segment matching FRigVMFunction_VisualLogSegment.
    pub fn log_segment(
        &mut self,
        category: &str,
        text: &str,
        start: [f64; 3],
        end: [f64; 3],
        color: FRigVMLinearColor,
        thickness: f32,
    ) {
        self.entries.push(FRigVMVisualLogEntry {
            category: category.to_string(),
            text: text.to_string(),
            color,
            shape: ERigVMVisualLogShape::Segment {
                start,
                end,
                thickness: thickness.max(0.0) as u16,
            },
        });
    }

    /// Record an arrow matching FRigVMFunction_VisualLogArrow.
    pub fn log_arrow(
        &mut self,
        category: &str,
        text: &str,
        start: [f64; 3],
        end: [f64; 3],
        color: FRigVMLinearColor,
        arrow_head_size: f32,
    ) {
        self.entries.push(FRigVMVisualLogEntry {
            category: category.to_string(),
            text: text.to_string(),
            color,
            shape: ERigVMVisualLogShape::Arrow {
                start,
                end,
                arrow_head_size: arrow_head_size.max(0.0) as u16,
            },
        });
    }
}
