use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_edits::FDynamicMeshEdits;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;
use crate::operations_mesh_mesh_cut::FMeshMeshCut;

/// CSG boolean operation type matching UE 6 FMeshBoolean::EBooleanOp.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EBooleanOp {
    #[default]
    Union,
    DifferenceAB,
    DifferenceBA,
    Intersect,
    TrimInside,
    TrimOutside,
    NewGroupInside,
    NewGroupOutside,
}

/// Mesh CSG boolean evaluator using generalized winding-number classification matching UE 6 FMeshBoolean.
#[derive(Debug, Clone)]
pub struct FMeshBoolean {
    pub operation: EBooleanOp,
    pub snap_tolerance: f64,
    pub winding_threshold: f64,
    pub simplify_along_new_edges: bool,
    pub result: FDynamicMesh3,
}

impl Default for FMeshBoolean {
    /// Construct a Union mesh boolean operator with UE 6 default winding threshold `0.5`.
    fn default() -> Self {
        Self {
            operation: EBooleanOp::Union,
            snap_tolerance: 1.0e-5,
            winding_threshold: 0.5,
            simplify_along_new_edges: true,
            result: FDynamicMesh3::default(),
        }
    }
}

impl FMeshBoolean {
    /// Compute the CSG boolean result between `mesh_a` and `mesh_b` into `self.result`.
    pub fn compute(&mut self, mesh_a: &FDynamicMesh3, mesh_b: &FDynamicMesh3) -> bool {
        let mut cut_a = mesh_a.clone();
        let mut cut_b = mesh_b.clone();

        let mut cutter_ab = FMeshMeshCut {
            snap_tolerance: self.snap_tolerance,
            ..FMeshMeshCut::default()
        };
        cutter_ab.find_intersections(&cut_a, &cut_b);
        cutter_ab.cut(&mut cut_a);

        let mut cutter_ba = FMeshMeshCut {
            snap_tolerance: self.snap_tolerance,
            ..FMeshMeshCut::default()
        };
        cutter_ba.find_intersections(&cut_b, &cut_a);
        cutter_ba.cut(&mut cut_b);

        let (keep_a_outside, keep_a_inside, keep_b_outside, keep_b_inside, flip_a, flip_b) =
            match self.operation {
                EBooleanOp::Union => (true, false, true, false, false, false),
                EBooleanOp::DifferenceAB => (true, false, false, true, false, true),
                EBooleanOp::DifferenceBA => (false, true, true, false, true, false),
                EBooleanOp::Intersect => (false, true, false, true, false, false),
                EBooleanOp::TrimInside => (true, false, false, false, false, false),
                EBooleanOp::TrimOutside => (false, true, false, false, false, false),
                EBooleanOp::NewGroupInside | EBooleanOp::NewGroupOutside => {
                    (true, true, false, false, false, false)
                }
            };

        let mut out = FDynamicMesh3::with_components(false, false, false, true);
        let group_a = out.allocate_triangle_group();
        let group_b = out.allocate_triangle_group();
        let group_inside = out.allocate_triangle_group();

        append_classified(
            &mut out,
            &cut_a,
            mesh_b,
            self.winding_threshold,
            keep_a_outside,
            keep_a_inside,
            flip_a,
            group_a,
            if matches!(
                self.operation,
                EBooleanOp::NewGroupInside | EBooleanOp::NewGroupOutside
            ) {
                group_inside
            } else {
                group_a
            },
        );
        if keep_b_outside || keep_b_inside {
            append_classified(
                &mut out,
                &cut_b,
                mesh_a,
                self.winding_threshold,
                keep_b_outside,
                keep_b_inside,
                flip_b,
                group_b,
                group_b,
            );
        }
        if flip_a && flip_b {
            FDynamicMeshEdits::reverse_orientation(&mut out, false);
        }
        self.result = out;
        true
    }
}

/// Evaluate exact Van Oosterom-Strackee solid-angle winding number of closed `mesh` at query point `p`.
pub fn fast_winding_number(mesh: &FDynamicMesh3, p: [f64; 3]) -> f64 {
    let mut sum_omega = 0.0;
    for tid in 0..mesh.max_triangle_id() {
        if !mesh.is_triangle(tid) {
            continue;
        }
        let tri = mesh.get_triangle(tid);
        let a = FMathd::sub3(mesh.get_vertex(tri.a), p);
        let b = FMathd::sub3(mesh.get_vertex(tri.b), p);
        let c = FMathd::sub3(mesh.get_vertex(tri.c), p);
        let la = FMathd::dot3(a, a).sqrt();
        let lb = FMathd::dot3(b, b).sqrt();
        let lc = FMathd::dot3(c, c).sqrt();
        let num = FMathd::dot3(a, FMathd::cross3(b, c));
        let den = la * lb * lc
            + FMathd::dot3(a, b) * lc
            + FMathd::dot3(b, c) * la
            + FMathd::dot3(c, a) * lb;
        sum_omega += 2.0 * num.atan2(den);
    }
    sum_omega / (4.0 * std::f64::consts::PI)
}

/// Filter and append triangles from `src` classified against `other` into `dst`.
#[allow(clippy::too_many_arguments)]
fn append_classified(
    dst: &mut FDynamicMesh3,
    src: &FDynamicMesh3,
    other: &FDynamicMesh3,
    winding_threshold: f64,
    keep_outside: bool,
    keep_inside: bool,
    flip: bool,
    outside_group: i32,
    inside_group: i32,
) {
    let mut v_map = vec![FDynamicMesh3::INVALID_ID; src.vertices.len()];
    for tid in 0..src.max_triangle_id() {
        if !src.is_triangle(tid) {
            continue;
        }
        let centroid = FDynamicMeshQueries::get_tri_centroid(src, tid);
        let wn = fast_winding_number(other, centroid).abs();
        let is_inside = wn >= winding_threshold;
        if (is_inside && !keep_inside) || (!is_inside && !keep_outside) {
            continue;
        }
        let tri = src.get_triangle(tid);
        let mut mapped = [0i32; 3];
        for (c, slot) in mapped.iter_mut().enumerate() {
            let v = tri.get(c);
            if v_map[v as usize] == FDynamicMesh3::INVALID_ID {
                v_map[v as usize] = dst.append_vertex(src.get_vertex(v));
            }
            *slot = v_map[v as usize];
        }
        let out_tri = if flip {
            FIndex3i::new(mapped[0], mapped[2], mapped[1])
        } else {
            FIndex3i::new(mapped[0], mapped[1], mapped[2])
        };
        let gid = if is_inside {
            inside_group
        } else {
            outside_group
        };
        dst.append_triangle(out_tri, gid);
    }
}
