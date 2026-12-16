use crate::exact_predicates::FExactPredicates;
use std::collections::BTreeMap;

/// Tetrahedron index tuple `(a, b, c, d)` matching UE 6 FIntVector4.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FTet4i {
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub d: i32,
}

/// Bowyer-Watson 3D Delaunay tetrahedralization solver matching UE 6 FDelaunay3.
#[derive(Debug, Default, Clone)]
pub struct FDelaunay3 {
    pub tetrahedra: Vec<FTet4i>,
}

impl FDelaunay3 {
    /// Compute the 3D Delaunay tetrahedralization of `points` using exact `orient3d` and `insphere`.
    pub fn triangulate(&mut self, points: &[[f64; 3]]) -> bool {
        self.tetrahedra.clear();
        let n = points.len();
        if n < 4 {
            return false;
        }
        let mut min_p = [f64::MAX; 3];
        let mut max_p = [f64::MIN; 3];
        for &p in points {
            for c in 0..3 {
                min_p[c] = min_p[c].min(p[c]);
                max_p[c] = max_p[c].max(p[c]);
            }
        }
        let dmax = (max_p[0] - min_p[0])
            .max(max_p[1] - min_p[1])
            .max(max_p[2] - min_p[2])
            .max(1.0)
            * 50.0;
        let mid = [
            0.5 * (min_p[0] + max_p[0]),
            0.5 * (min_p[1] + max_p[1]),
            0.5 * (min_p[2] + max_p[2]),
        ];
        let mut all_pts = Vec::with_capacity(n + 4);
        all_pts.extend_from_slice(points);
        let s0 = n;
        let s1 = n + 1;
        let s2 = n + 2;
        let s3 = n + 3;
        all_pts.push([mid[0] - dmax, mid[1] - dmax, mid[2] - dmax]);
        all_pts.push([mid[0] + dmax, mid[1] - dmax, mid[2] - dmax]);
        all_pts.push([mid[0], mid[1] + dmax, mid[2] - dmax]);
        all_pts.push([mid[0], mid[1], mid[2] + dmax]);

        let mut root = FTet4i {
            a: s0 as i32,
            b: s1 as i32,
            c: s2 as i32,
            d: s3 as i32,
        };
        if FExactPredicates::orient3d(
            all_pts[root.a as usize],
            all_pts[root.b as usize],
            all_pts[root.c as usize],
            all_pts[root.d as usize],
        ) < 0.0
        {
            std::mem::swap(&mut root.b, &mut root.c);
        }
        let mut tets = vec![root];
        for (pi, &pt) in points.iter().enumerate() {
            let mut bad = vec![false; tets.len()];
            let mut face_counts: BTreeMap<[i32; 3], (i32, [i32; 3])> = BTreeMap::new();
            for (ti, t) in tets.iter().enumerate() {
                if FExactPredicates::insphere(
                    all_pts[t.a as usize],
                    all_pts[t.b as usize],
                    all_pts[t.c as usize],
                    all_pts[t.d as usize],
                    pt,
                ) > 0.0
                {
                    bad[ti] = true;
                    let faces = [
                        [t.a, t.b, t.c],
                        [t.a, t.d, t.b],
                        [t.b, t.d, t.c],
                        [t.c, t.d, t.a],
                    ];
                    for f in faces {
                        let mut key = f;
                        key.sort_unstable();
                        let entry = face_counts.entry(key).or_insert((0, f));
                        entry.0 += 1;
                    }
                }
            }
            let mut next_tets = Vec::with_capacity(tets.len() + 4);
            for (ti, t) in tets.into_iter().enumerate() {
                if !bad[ti] {
                    next_tets.push(t);
                }
            }
            for (_, (count, f)) in face_counts {
                if count == 1 {
                    let mut tet = FTet4i {
                        a: f[0],
                        b: f[1],
                        c: f[2],
                        d: pi as i32,
                    };
                    let orient = FExactPredicates::orient3d(
                        all_pts[tet.a as usize],
                        all_pts[tet.b as usize],
                        all_pts[tet.c as usize],
                        all_pts[tet.d as usize],
                    );
                    if orient.abs() > 1.0e-12 {
                        if orient < 0.0 {
                            std::mem::swap(&mut tet.b, &mut tet.c);
                        }
                        next_tets.push(tet);
                    }
                }
            }
            tets = next_tets;
        }
        let n_i32 = n as i32;
        self.tetrahedra = tets
            .into_iter()
            .filter(|t| t.a < n_i32 && t.b < n_i32 && t.c < n_i32 && t.d < n_i32)
            .collect();
        !self.tetrahedra.is_empty()
    }
}
