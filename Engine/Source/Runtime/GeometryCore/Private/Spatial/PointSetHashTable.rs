use crate::math_util::FMathd;
use std::collections::BTreeMap;

/// Uniform 3D spatial hash grid for radius queries over indexed point sets matching UE 6 FPointSetHashtable.
#[derive(Debug, Default, Clone)]
pub struct FPointSetHashtable {
    pub origin: [f64; 3],
    pub cell_size: f64,
    pub grid: BTreeMap<[i32; 3], Vec<i32>>,
    pub points: Vec<[f64; 3]>,
}

impl FPointSetHashtable {
    /// Build a uniform spatial hash grid over `points` with cell width `cell_size`.
    pub fn build(&mut self, points: &[[f64; 3]], cell_size: f64, origin: [f64; 3]) {
        self.origin = origin;
        self.cell_size = cell_size.max(FMathd::ZERO_TOLERANCE);
        self.grid.clear();
        self.points = points.to_vec();
        for (idx, &pt) in points.iter().enumerate() {
            let cell = self.to_grid(pt);
            self.grid.entry(cell).or_default().push(idx as i32);
        }
    }

    /// Map a 3D world point to integer cell coordinates.
    pub fn to_grid(&self, pt: [f64; 3]) -> [i32; 3] {
        [
            ((pt[0] - self.origin[0]) / self.cell_size).floor() as i32,
            ((pt[1] - self.origin[1]) / self.cell_size).floor() as i32,
            ((pt[2] - self.origin[2]) / self.cell_size).floor() as i32,
        ]
    }

    /// Find all point indices strictly within `query_radius` of `query_pt`.
    pub fn find_points_in_ball(&self, query_pt: [f64; 3], query_radius: f64) -> Vec<i32> {
        let mut out = Vec::new();
        if self.cell_size <= 0.0 || query_radius <= 0.0 {
            return out;
        }
        let radius_sq = query_radius * query_radius;
        let min_c = self.to_grid([
            query_pt[0] - query_radius,
            query_pt[1] - query_radius,
            query_pt[2] - query_radius,
        ]);
        let max_c = self.to_grid([
            query_pt[0] + query_radius,
            query_pt[1] + query_radius,
            query_pt[2] + query_radius,
        ]);
        for x in min_c[0]..=max_c[0] {
            for y in min_c[1]..=max_c[1] {
                for z in min_c[2]..=max_c[2] {
                    if let Some(list) = self.grid.get(&[x, y, z]) {
                        for &vid in list {
                            let d = FMathd::sub3(query_pt, self.points[vid as usize]);
                            if FMathd::dot3(d, d) < radius_sq {
                                out.push(vid);
                            }
                        }
                    }
                }
            }
        }
        out
    }
}
