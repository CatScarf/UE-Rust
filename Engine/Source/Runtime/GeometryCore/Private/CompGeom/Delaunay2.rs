use crate::exact_predicates::FExactPredicates;
use crate::index_util::FIndex3i;
use std::collections::BTreeMap;

/// Bowyer-Watson 2D Delaunay triangulation solver matching UE 6 FDelaunay2.
#[derive(Debug, Default, Clone)]
pub struct FDelaunay2 {
    pub triangles: Vec<FIndex3i>,
}

impl FDelaunay2 {
    /// Compute the 2D Delaunay triangulation of `points` using exact `orient2d` and `incircle` predicates.
    pub fn triangulate(&mut self, points: &[[f64; 2]]) -> bool {
        self.triangles.clear();
        let n = points.len();
        if n < 3 {
            return false;
        }
        let mut min_x = f64::MAX;
        let mut min_y = f64::MAX;
        let mut max_x = f64::MIN;
        let mut max_y = f64::MIN;
        for &p in points {
            min_x = min_x.min(p[0]);
            min_y = min_y.min(p[1]);
            max_x = max_x.max(p[0]);
            max_y = max_y.max(p[1]);
        }
        let dx = (max_x - min_x).max(1.0);
        let dy = (max_y - min_y).max(1.0);
        let dmax = dx.max(dy) * 20.0;
        let mid_x = 0.5 * (min_x + max_x);
        let mid_y = 0.5 * (min_y + max_y);

        let mut all_pts = Vec::with_capacity(n + 3);
        all_pts.extend_from_slice(points);
        let s0 = n;
        let s1 = n + 1;
        let s2 = n + 2;
        all_pts.push([mid_x - dmax, mid_y - dmax]);
        all_pts.push([mid_x + dmax, mid_y - dmax]);
        all_pts.push([mid_x, mid_y + dmax]);

        let mut tris = vec![FIndex3i::new(s0 as i32, s1 as i32, s2 as i32)];
        for (pi, &pt) in points.iter().enumerate() {
            let mut bad_mask = vec![false; tris.len()];
            let mut edge_counts: BTreeMap<(i32, i32), i32> = BTreeMap::new();
            for (ti, t) in tris.iter().enumerate() {
                let a = all_pts[t.a as usize];
                let b = all_pts[t.b as usize];
                let c = all_pts[t.c as usize];
                if FExactPredicates::incircle(a, b, c, pt) > 0.0 {
                    bad_mask[ti] = true;
                    for (u, v) in [(t.a, t.b), (t.b, t.c), (t.c, t.a)] {
                        if let Some(rev) = edge_counts.get_mut(&(v, u))
                            && *rev > 0
                        {
                            *rev -= 1;
                        } else {
                            *edge_counts.entry((u, v)).or_insert(0) += 1;
                        }
                    }
                }
            }
            let mut next_tris = Vec::with_capacity(tris.len() + 2);
            for (ti, t) in tris.into_iter().enumerate() {
                if !bad_mask[ti] {
                    next_tris.push(t);
                }
            }
            for ((u, v), count) in edge_counts {
                if count > 0 {
                    let mut tri = FIndex3i::new(u, v, pi as i32);
                    if FExactPredicates::orient2d(
                        all_pts[tri.a as usize],
                        all_pts[tri.b as usize],
                        all_pts[tri.c as usize],
                    ) < 0.0
                    {
                        std::mem::swap(&mut tri.b, &mut tri.c);
                    }
                    next_tris.push(tri);
                }
            }
            tris = next_tris;
        }
        let n_i32 = n as i32;
        self.triangles = tris
            .into_iter()
            .filter(|t| t.a < n_i32 && t.b < n_i32 && t.c < n_i32)
            .collect();
        !self.triangles.is_empty()
    }
}
