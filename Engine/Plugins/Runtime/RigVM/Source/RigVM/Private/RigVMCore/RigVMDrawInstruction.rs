use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Primitive topology matching UE 6 ERigVMDrawSettings::Primitive.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ERigVMDrawPrimitive {
    #[default]
    Points = 0,
    Lines = 1,
    LineStrip = 2,
    DynamicMesh = 3,
    Text = 4,
}

/// Scene depth priority group matching UE 6 ESceneDepthPriorityGroup.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMDepthPriority {
    World = 0,
    #[default]
    Foreground = 1,
}

/// Dynamic mesh vertex used by cone and plane draw instructions.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMDynamicMeshVertex {
    pub position: [f32; 3],
    pub color: [u8; 4],
}

/// Single debug draw command matching UE 6 FRigVMDrawInstruction.
#[derive(Debug, Clone)]
pub struct FRigVMDrawInstruction {
    pub name: String,
    pub primitive_type: ERigVMDrawPrimitive,
    pub positions: Vec<[f64; 3]>,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub transform: FTransform,
    pub depth_priority: ERigVMDepthPriority,
    pub lifetime: f32,
    pub text: String,
    pub font_scale: f32,
    pub mesh_verts: Vec<FRigVMDynamicMeshVertex>,
    pub mesh_indices: Vec<u32>,
    pub has_material_proxy: bool,
}

impl Default for FRigVMDrawInstruction {
    /// Construct a default red point draw instruction with identity transform.
    fn default() -> Self {
        Self {
            name: String::new(),
            primitive_type: ERigVMDrawPrimitive::Points,
            positions: Vec::new(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            transform: FTransform::identity(),
            depth_priority: ERigVMDepthPriority::Foreground,
            lifetime: -1.0,
            text: String::new(),
            font_scale: 1.0,
            mesh_verts: Vec::new(),
            mesh_indices: Vec::new(),
            has_material_proxy: false,
        }
    }
}

impl FRigVMDrawInstruction {
    /// Construct a typed draw instruction with explicit style and transform.
    pub fn new(
        primitive_type: ERigVMDrawPrimitive,
        color: FRigVMLinearColor,
        thickness: f32,
        transform: FTransform,
        depth_priority: ERigVMDepthPriority,
        lifetime: f32,
    ) -> Self {
        Self {
            primitive_type,
            color,
            thickness,
            transform,
            depth_priority,
            lifetime,
            ..Self::default()
        }
    }

    /// Return true when this instruction holds valid geometry or text payload.
    pub fn is_valid(&self) -> bool {
        match self.primitive_type {
            ERigVMDrawPrimitive::DynamicMesh => {
                !self.mesh_verts.is_empty()
                    && !self.mesh_indices.is_empty()
                    && self.has_material_proxy
            }
            ERigVMDrawPrimitive::Text => !self.positions.is_empty() && !self.text.is_empty(),
            ERigVMDrawPrimitive::Points
            | ERigVMDrawPrimitive::Lines
            | ERigVMDrawPrimitive::LineStrip => !self.positions.is_empty(),
        }
    }
}
