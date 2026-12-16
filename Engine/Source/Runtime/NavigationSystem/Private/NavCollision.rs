use crate::navigation_system_types::FNavBox;
use ue_core::transform::FVector;

/// Cylindrical obstacle primitive inside UNavCollision matching UE 6 FNavCollisionCylinder.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FNavCollisionCylinder {
    pub offset: FVector,
    pub radius: f32,
    pub height: f32,
}

/// Box obstacle primitive inside UNavCollision matching UE 6 FNavCollisionBox.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FNavCollisionBox {
    pub offset: FVector,
    pub extent: FVector,
}

/// Indexed triangle/convex vertex buffer matching UE 6 FNavCollisionConvex.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavCollisionConvex {
    pub vertex_buffer: Vec<FVector>,
    pub index_buffer: Vec<i32>,
}

/// Cooked/runtime navigation collision representation for static meshes matching UE 6 UNavCollision.
#[derive(Debug, Clone, PartialEq)]
pub struct UNavCollision {
    pub cylinder_collision: Vec<FNavCollisionCylinder>,
    pub box_collision: Vec<FNavCollisionBox>,
    pub tri_mesh_collision: FNavCollisionConvex,
    pub convex_collision: FNavCollisionConvex,
    pub convex_shape_indices: Vec<i32>,
    pub area_class_name: String,
    pub gather_convex_geometry: bool,
    pub create_on_client: bool,
    pub is_dynamic_obstacle: bool,
    pub bounds: FNavBox,
}

impl Default for UNavCollision {
    /// Construct a UNavCollision matching UE 6 defaults.
    fn default() -> Self {
        Self {
            cylinder_collision: Vec::new(),
            box_collision: Vec::new(),
            tri_mesh_collision: FNavCollisionConvex::default(),
            convex_collision: FNavCollisionConvex::default(),
            convex_shape_indices: Vec::new(),
            area_class_name: "NavArea_Null".to_string(),
            gather_convex_geometry: true,
            create_on_client: true,
            is_dynamic_obstacle: false,
            bounds: FNavBox::default(),
        }
    }
}

impl UNavCollision {
    /// Recompute local bounding box across all cylinders, boxes, and exported geometry vertices.
    pub fn recompute_bounds(&mut self) -> FNavBox {
        let mut b = FNavBox::default();
        for c in &self.cylinder_collision {
            let r = f64::from(c.radius);
            let h = f64::from(c.height);
            b.contain_point([c.offset[0] - r, c.offset[1] - r, c.offset[2]]);
            b.contain_point([c.offset[0] + r, c.offset[1] + r, c.offset[2] + h]);
        }
        for bx in &self.box_collision {
            b.contain_point([
                bx.offset[0] - bx.extent[0],
                bx.offset[1] - bx.extent[1],
                bx.offset[2] - bx.extent[2],
            ]);
            b.contain_point([
                bx.offset[0] + bx.extent[0],
                bx.offset[1] + bx.extent[1],
                bx.offset[2] + bx.extent[2],
            ]);
        }
        for &v in &self.tri_mesh_collision.vertex_buffer {
            b.contain_point(v);
        }
        for &v in &self.convex_collision.vertex_buffer {
            b.contain_point(v);
        }
        self.bounds = b;
        b
    }

    /// Return true when either convex or triangle-mesh navigation geometry is populated.
    pub fn has_convex_geometry(&self) -> bool {
        !self.convex_collision.vertex_buffer.is_empty()
            || !self.cylinder_collision.is_empty()
            || !self.box_collision.is_empty()
    }
}
