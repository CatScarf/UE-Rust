use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::FIndex3i;

/// Stair geometry style matching UE 6 FStairGenerator::EStairStyle.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EStairStyle {
    #[default]
    Solid,
    Floating,
}

/// Linear staircase generator supporting solid and floating steps matching UE 6 FStairGenerator.
#[derive(Debug, Clone)]
pub struct FStairGenerator {
    pub shape: FMeshShapeGenerator,
    pub stair_style: EStairStyle,
    pub num_steps: usize,
    pub step_width: f64,
    pub step_height: f64,
    pub step_depth: f64,
}

impl Default for FStairGenerator {
    /// Construct an 8-step solid staircase generator.
    fn default() -> Self {
        Self {
            shape: FMeshShapeGenerator::default(),
            stair_style: EStairStyle::Solid,
            num_steps: 8,
            step_width: 100.0,
            step_height: 20.0,
            step_depth: 30.0,
        }
    }
}

impl FStairGenerator {
    /// Generate the staircase mesh matching `self.stair_style`.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        self.shape = FMeshShapeGenerator::default();
        let steps = self.num_steps.max(1);
        for s in 0..steps {
            let x0 = s as f64 * self.step_depth;
            let x1 = x0 + self.step_depth;
            let z0 = match self.stair_style {
                EStairStyle::Solid => 0.0,
                EStairStyle::Floating => s as f64 * self.step_height,
            };
            let z1 = (s + 1) as f64 * self.step_height;
            let y0 = -0.5 * self.step_width;
            let y1 = 0.5 * self.step_width;
            append_box(&mut self.shape, [x0, y0, z0], [x1, y1, z1], s as i32);
        }
        &self.shape
    }
}

/// Append a 12-triangle axis-aligned step box to `shape`.
fn append_box(shape: &mut FMeshShapeGenerator, min: [f64; 3], max: [f64; 3], group: i32) {
    let base = shape.vertices.len() as i32;
    let corners = [
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], min[1], max[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ];
    for c in corners {
        shape.vertices.push(c);
        shape.uvs.push([0.0, 0.0]);
        shape.normals.push([0.0, 0.0, 1.0]);
    }
    let quads = [
        (0, 3, 2, 1),
        (4, 5, 6, 7),
        (0, 1, 5, 4),
        (2, 3, 7, 6),
        (0, 4, 7, 3),
        (1, 2, 6, 5),
    ];
    for (a, b, c, d) in quads {
        shape
            .triangles
            .push(FIndex3i::new(base + a, base + b, base + c));
        shape.triangle_polygon_ids.push(group);
        shape
            .triangles
            .push(FIndex3i::new(base + a, base + c, base + d));
        shape.triangle_polygon_ids.push(group);
    }
}
