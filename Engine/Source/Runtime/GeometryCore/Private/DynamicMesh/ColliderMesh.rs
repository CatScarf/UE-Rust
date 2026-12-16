use crate::TMeshAABBTree3;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::{FIndex3i, INVALID_ID};
use crate::intersection_queries3::ray_triangle_intersection;
use crate::math_util::FMathd;

/// Build configuration matching UE 6 FColliderMesh::FBuildOptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FColliderBuildOptions {
    pub build_aabb_tree: bool,
    pub build_vertex_map: bool,
    pub build_triangle_map: bool,
}

impl Default for FColliderBuildOptions {
    /// Default options build the AABB tree and source ID remaps.
    fn default() -> Self {
        Self {
            build_aabb_tree: true,
            build_vertex_map: true,
            build_triangle_map: true,
        }
    }
}

/// Compact read-only collision mesh backed by TMeshAABBTree3 matching UE 6 FColliderMesh.
#[derive(Default)]
pub struct FColliderMesh {
    pub vertices: Vec<[f64; 3]>,
    pub source_vertex_ids: Vec<i32>,
    pub triangles: Vec<FIndex3i>,
    pub source_triangle_ids: Vec<i32>,
    pub source_was_compact_v: bool,
    pub source_was_compact_t: bool,
    pub aabb_tree: TMeshAABBTree3,
}

impl FColliderMesh {
    /// Construct and initialize a collider mesh from `source_mesh`.
    pub fn from_mesh(source_mesh: &FDynamicMesh3, options: FColliderBuildOptions) -> Self {
        let mut out = Self::default();
        out.initialize(source_mesh, options);
        out
    }

    /// Clear all stored vertices, triangles, maps, and spatial hierarchy.
    pub fn reset(&mut self) {
        self.vertices.clear();
        self.source_vertex_ids.clear();
        self.triangles.clear();
        self.source_triangle_ids.clear();
        self.source_was_compact_v = true;
        self.source_was_compact_t = true;
        self.aabb_tree = TMeshAABBTree3::default();
    }

    /// Compact `source_mesh` vertices/triangles and optionally build the AABB tree.
    pub fn initialize(&mut self, source_mesh: &FDynamicMesh3, options: FColliderBuildOptions) {
        self.reset();
        self.source_was_compact_v = source_mesh.vertex_count == source_mesh.vertices.len();
        self.source_was_compact_t = source_mesh.triangle_count == source_mesh.triangles.len();

        let mut src_to_compact = vec![INVALID_ID; source_mesh.vertices.len()];
        for vid in 0..source_mesh.vertices.len() {
            if !source_mesh.vertex_valid[vid] {
                continue;
            }
            let compact_vid = self.vertices.len() as i32;
            src_to_compact[vid] = compact_vid;
            self.vertices.push(source_mesh.vertices[vid]);
            if options.build_vertex_map && !self.source_was_compact_v {
                self.source_vertex_ids.push(vid as i32);
            }
        }

        for tid in 0..source_mesh.triangles.len() {
            if !source_mesh.triangle_valid[tid] {
                continue;
            }
            let mut tri = source_mesh.triangles[tid];
            if !self.source_was_compact_v {
                tri = FIndex3i::new(
                    src_to_compact[tri.a as usize],
                    src_to_compact[tri.b as usize],
                    src_to_compact[tri.c as usize],
                );
            }
            self.triangles.push(tri);
            if options.build_triangle_map && !self.source_was_compact_t {
                self.source_triangle_ids.push(tid as i32);
            }
        }

        if options.build_aabb_tree {
            let faces: Vec<[[f32; 3]; 3]> = self
                .triangles
                .iter()
                .map(|t| {
                    let a = self.vertices[t.a as usize];
                    let b = self.vertices[t.b as usize];
                    let c = self.vertices[t.c as usize];
                    [
                        [a[0] as f32, a[1] as f32, a[2] as f32],
                        [b[0] as f32, b[1] as f32, b[2] as f32],
                        [c[0] as f32, c[1] as f32, c[2] as f32],
                    ]
                })
                .collect();
            self.aabb_tree = TMeshAABBTree3::build(&faces);
        }
    }

    /// Map a compact collider vertex ID back to its source mesh vertex ID.
    pub fn get_source_vertex_id(&self, vertex_id: i32) -> i32 {
        if self.source_was_compact_v {
            vertex_id
        } else if vertex_id >= 0 {
            self.source_vertex_ids
                .get(vertex_id as usize)
                .copied()
                .unwrap_or(INVALID_ID)
        } else {
            INVALID_ID
        }
    }

    /// Map a compact collider triangle ID back to its source mesh triangle ID.
    pub fn get_source_triangle_id(&self, triangle_id: i32) -> i32 {
        if self.source_was_compact_t {
            triangle_id
        } else if triangle_id >= 0 {
            self.source_triangle_ids
                .get(triangle_id as usize)
                .copied()
                .unwrap_or(INVALID_ID)
        } else {
            INVALID_ID
        }
    }

    /// Return the three 3D corner vertices of compact triangle `tid`.
    pub fn get_tri_vertices(&self, tid: i32) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
        let tri = self.triangles.get(usize::try_from(tid).ok()?)?;
        Some((
            self.vertices[tri.a as usize],
            self.vertices[tri.b as usize],
            self.vertices[tri.c as usize],
        ))
    }

    /// Find the nearest forward ray hit returning `(ray_t, hit_tid, barycentric)`.
    pub fn find_nearest_hit_triangle(
        &self,
        ray_origin: [f64; 3],
        ray_dir: [f64; 3],
    ) -> Option<(f64, i32, [f64; 3])> {
        let origin = [
            ray_origin[0] as f32,
            ray_origin[1] as f32,
            ray_origin[2] as f32,
        ];
        let dir = [ray_dir[0] as f32, ray_dir[1] as f32, ray_dir[2] as f32];
        let (tid, _) =
            self.aabb_tree
                .find_nearest_hit_triangle(origin, dir, f32::INFINITY, |tri_idx| {
                    let tri = self.triangles[tri_idx];
                    ray_triangle_intersection(
                        ray_origin,
                        ray_dir,
                        self.vertices[tri.a as usize],
                        self.vertices[tri.b as usize],
                        self.vertices[tri.c as usize],
                    )
                    .map(|(t, _, _)| t as f32)
                })?;
        let tri = self.triangles[tid];
        let (t, u, v) = ray_triangle_intersection(
            ray_origin,
            ray_dir,
            self.vertices[tri.a as usize],
            self.vertices[tri.b as usize],
            self.vertices[tri.c as usize],
        )?;
        Some((t, tid as i32, [1.0 - u - v, u, v]))
    }

    /// Find the nearest triangle to `point` returning `(triangle_id, squared_distance, closest_point)`.
    pub fn find_nearest_triangle(&self, point: [f64; 3]) -> Option<(i32, f64, [f64; 3])> {
        let mut best_tid = INVALID_ID;
        let mut best_dist_sq = f64::INFINITY;
        let mut best_pt = point;
        for (tid, tri) in self.triangles.iter().enumerate() {
            let closest = closest_point_on_triangle(
                point,
                self.vertices[tri.a as usize],
                self.vertices[tri.b as usize],
                self.vertices[tri.c as usize],
            );
            let d = FMathd::sub3(point, closest);
            let dist_sq = FMathd::dot3(d, d);
            if dist_sq < best_dist_sq {
                best_dist_sq = dist_sq;
                best_tid = tid as i32;
                best_pt = closest;
            }
        }
        (best_tid != INVALID_ID).then_some((best_tid, best_dist_sq, best_pt))
    }
}

/// Projection target onto an FColliderMesh matching UE 6 FColliderMeshProjectionTarget.
pub struct FColliderMeshProjectionTarget<'a> {
    pub collider_mesh: &'a FColliderMesh,
}

impl<'a> FColliderMeshProjectionTarget<'a> {
    /// Project `point` onto the nearest point on the collider mesh surface.
    pub fn project(&self, point: [f64; 3]) -> [f64; 3] {
        self.collider_mesh
            .find_nearest_triangle(point)
            .map_or(point, |(_, _, pt)| pt)
    }

    /// Project `point` onto the collider mesh and also return the hit triangle unit normal.
    pub fn project_with_normal(&self, point: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let Some((tid, _, pt)) = self.collider_mesh.find_nearest_triangle(point) else {
            return (point, [0.0, 0.0, 1.0]);
        };
        let normal = self
            .collider_mesh
            .get_tri_vertices(tid)
            .map_or([0.0, 0.0, 1.0], |(a, b, c)| {
                FMathd::triangle_normal(a, b, c)
            });
        (pt, normal)
    }
}

/// Compute the closest point on triangle `(a, b, c)` to query `p` (Ericson Voronoi regions).
fn closest_point_on_triangle(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let ab = FMathd::sub3(b, a);
    let ac = FMathd::sub3(c, a);
    let ap = FMathd::sub3(p, a);
    let d1 = FMathd::dot3(ab, ap);
    let d2 = FMathd::dot3(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = FMathd::sub3(p, b);
    let d3 = FMathd::dot3(ab, bp);
    let d4 = FMathd::dot3(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return FMathd::add3(a, FMathd::scale3(ab, v));
    }
    let cp = FMathd::sub3(p, c);
    let d5 = FMathd::dot3(ab, cp);
    let d6 = FMathd::dot3(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return FMathd::add3(a, FMathd::scale3(ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return FMathd::add3(b, FMathd::scale3(FMathd::sub3(c, b), w));
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    FMathd::add3(
        a,
        FMathd::add3(FMathd::scale3(ab, v), FMathd::scale3(ac, w)),
    )
}
