use super::{FProcMeshSection, FProcMeshTangent, FProcMeshVertex};

pub struct UKismetProceduralMeshLibrary;

impl UKismetProceduralMeshLibrary {
    /// Split a quad along its second-to-fourth diagonal while retaining winding.
    pub fn convert_quad_to_triangles([a, b, c, d]: [i32; 4]) -> [i32; 6] {
        [a, b, d, b, c, d]
    }

    /// Enumerate an X-major grid with either clockwise or counter-clockwise faces.
    pub fn create_grid_mesh_triangles(x: i32, y: i32, winding: bool) -> Result<Vec<i32>, String> {
        if x < 2 || y < 2 {
            return Ok(Vec::new());
        }
        let size = x.checked_mul(y).ok_or("Grid vertex count overflow")?;
        let indices = 6 * (size - x - y + 1) as usize;
        let mut output = Vec::new();
        output
            .try_reserve_exact(indices)
            .map_err(|e| format!("Grid index allocation: {e}"))?;
        for column in 0..x - 1 {
            for row in 0..y - 1 {
                let a = column * y + row;
                let mut cell = [a, a + y, a + y + 1, a + 1];
                if !winding {
                    cell.swap(1, 3)
                }
                output.extend(Self::convert_quad_to_triangles(cell));
            }
        }
        Ok(output)
    }

    /// Construct the six box faces from signed local normal and tangent axes.
    pub fn generate_box_mesh(radius: [f64; 3]) -> Result<FProcMeshSection, String> {
        if !radius.iter().all(|v| (*v as f32).is_finite()) {
            return Err("Invalid box dimensions".into());
        }
        let mut result = FProcMeshSection::default();
        for (n, u) in [(3, -2), (-1, -2), (2, -1), (1, 2), (-2, 1), (-3, 2)] {
            let axis = |id: i32| {
                std::array::from_fn::<_, 3, _>(|i| {
                    if i + 1 == id.unsigned_abs() as usize {
                        f64::from(id.signum())
                    } else {
                        0.
                    }
                })
            };
            let normal = axis(n);
            let tangent_x = axis(u);
            let [a, b, c] = normal;
            let [x, y, z] = tangent_x;
            let vertical = [b * z - c * y, c * x - a * z, a * y - b * x];
            let first = result.vertices.len();
            for uv in [[0., 0.], [0., 1.], [1., 1.], [1., 0.]] {
                let position = std::array::from_fn(|i| {
                    radius[i]
                        * (normal[i]
                            + (2. * uv[0] - 1.) * tangent_x[i]
                            + (2. * uv[1] - 1.) * vertical[i])
                });
                result.vertices.push(FProcMeshVertex {
                    position,
                    normal,
                    uv: [uv, [0.; 2], [0.; 2], [0.; 2]],
                    tangent: FProcMeshTangent {
                        tangent_x,
                        flip_tangent_y: false,
                    },
                    ..Default::default()
                });
            }
            result.triangles.extend([
                [first, first + 1, first + 3],
                [first + 1, first + 2, first + 3],
            ]);
        }
        result.refit();
        Ok(result)
    }
}
