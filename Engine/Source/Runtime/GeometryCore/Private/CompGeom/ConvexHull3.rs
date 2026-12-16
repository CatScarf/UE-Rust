use crate::exact_predicates::FExactPredicates;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;
use std::collections::BTreeMap;

/// 3D incremental convex hull solver matching UE 6 TConvexHull3<double>.
#[derive(Debug, Default, Clone)]
pub struct FConvexHull3d {
    pub dimension: i32,
    pub triangles: Vec<FIndex3i>,
}

impl FConvexHull3d {
    /// Return true when a 3D convex hull polyhedron was computed.
    pub fn is_solution_available(&self) -> bool {
        self.dimension == 3 && self.triangles.len() >= 4
    }

    /// Clear previously computed hull faces.
    pub fn empty(&mut self) {
        self.dimension = 0;
        self.triangles.clear();
    }

    /// Compute the 3D convex hull of `points` using incremental horizon-ridge expansion.
    pub fn solve(&mut self, points: &[[f64; 3]]) -> bool {
        self.empty();
        if points.len() < 4 {
            return false;
        }
        let Some((i0, i1, i2, i3)) = find_initial_tetrahedron(points) else {
            self.dimension = 2;
            return false;
        };
        let mut faces = vec![
            FIndex3i::new(i0 as i32, i1 as i32, i2 as i32),
            FIndex3i::new(i0 as i32, i3 as i32, i1 as i32),
            FIndex3i::new(i1 as i32, i3 as i32, i2 as i32),
            FIndex3i::new(i2 as i32, i3 as i32, i0 as i32),
        ];
        let interior = FMathd::scale3(
            FMathd::add3(
                FMathd::add3(points[i0], points[i1]),
                FMathd::add3(points[i2], points[i3]),
            ),
            0.25,
        );
        for f in &mut faces {
            if FExactPredicates::orient3d(
                points[f.a as usize],
                points[f.b as usize],
                points[f.c as usize],
                interior,
            ) < 0.0
            {
                std::mem::swap(&mut f.b, &mut f.c);
            }
        }
        for (p_idx, &pt) in points.iter().enumerate() {
            if p_idx == i0 || p_idx == i1 || p_idx == i2 || p_idx == i3 {
                continue;
            }
            let mut visible = Vec::new();
            for (fi, f) in faces.iter().enumerate() {
                if FExactPredicates::orient3d(
                    points[f.a as usize],
                    points[f.b as usize],
                    points[f.c as usize],
                    pt,
                ) < -1.0e-12
                {
                    visible.push(fi);
                }
            }
            if visible.is_empty() {
                continue;
            }
            let mut edge_counts: BTreeMap<(i32, i32), i32> = BTreeMap::new();
            let mut visible_mask = vec![false; faces.len()];
            for &fi in &visible {
                visible_mask[fi] = true;
                let f = faces[fi];
                for (u, v) in [(f.a, f.b), (f.b, f.c), (f.c, f.a)] {
                    if let Some(rev) = edge_counts.get_mut(&(v, u))
                        && *rev > 0
                    {
                        *rev -= 1;
                    } else {
                        *edge_counts.entry((u, v)).or_insert(0) += 1;
                    }
                }
            }
            let mut next_faces = Vec::with_capacity(faces.len());
            for (fi, f) in faces.into_iter().enumerate() {
                if !visible_mask[fi] {
                    next_faces.push(f);
                }
            }
            for ((u, v), count) in edge_counts {
                if count > 0 {
                    next_faces.push(FIndex3i::new(u, v, p_idx as i32));
                }
            }
            faces = next_faces;
        }
        self.dimension = 3;
        self.triangles = faces;
        true
    }
}

/// Find four non-coplanar point indices to seed the 3D convex hull.
fn find_initial_tetrahedron(points: &[[f64; 3]]) -> Option<(usize, usize, usize, usize)> {
    let i0 = 0usize;
    let i1 = (1..points.len()).max_by(|&a, &b| {
        FMathd::dist_sq3(points[i0], points[a]).total_cmp(&FMathd::dist_sq3(points[i0], points[b]))
    })?;
    if FMathd::dist_sq3(points[i0], points[i1]) <= 1.0e-16 {
        return None;
    }
    let e01 = FMathd::sub3(points[i1], points[i0]);
    let i2 = (0..points.len()).max_by(|&a, &b| {
        let aa = FMathd::len_sq3(FMathd::cross3(e01, FMathd::sub3(points[a], points[i0])));
        let bb = FMathd::len_sq3(FMathd::cross3(e01, FMathd::sub3(points[b], points[i0])));
        aa.total_cmp(&bb)
    })?;
    if FMathd::len_sq3(FMathd::cross3(e01, FMathd::sub3(points[i2], points[i0]))) <= 1.0e-16 {
        return None;
    }
    let i3 = (0..points.len()).max_by(|&a, &b| {
        let va = FExactPredicates::orient3d(points[i0], points[i1], points[i2], points[a]).abs();
        let vb = FExactPredicates::orient3d(points[i0], points[i1], points[i2], points[b]).abs();
        va.total_cmp(&vb)
    })?;
    if FExactPredicates::orient3d(points[i0], points[i1], points[i2], points[i3]).abs() <= 1.0e-12 {
        return None;
    }
    Some((i0, i1, i2, i3))
}
