use crate::exact_predicates::FExactPredicates;

/// 2D Convex Hull solver using Andrew's monotone chain with exact orient2d matching UE 6 TConvexHull2<double>.
#[derive(Debug, Default, Clone)]
pub struct FConvexHull2d {
    pub dimension: i32,
    pub hull_indices: Vec<usize>,
}

impl FConvexHull2d {
    /// Return true when a non-degenerate 2D convex hull was computed.
    pub fn is_solution_available(&self) -> bool {
        self.dimension == 2
    }

    /// Clear any previously computed hull indices.
    pub fn empty(&mut self) {
        self.dimension = 0;
        self.hull_indices.clear();
    }

    /// Compute the counter-clockwise 2D convex hull of `points`, storing original vertex indices.
    pub fn solve(&mut self, points: &[[f64; 2]]) -> bool {
        self.empty();
        if points.len() < 3 {
            self.dimension = if points.is_empty() { 0 } else { 1 };
            return false;
        }
        let mut order: Vec<usize> = (0..points.len()).collect();
        order.sort_by(|&i, &j| {
            points[i][0]
                .total_cmp(&points[j][0])
                .then_with(|| points[i][1].total_cmp(&points[j][1]))
        });
        let mut lower: Vec<usize> = Vec::with_capacity(order.len());
        for &idx in &order {
            while lower.len() >= 2 {
                let a = points[lower[lower.len() - 2]];
                let b = points[lower[lower.len() - 1]];
                let c = points[idx];
                if FExactPredicates::orient2d(a, b, c) <= 0.0 {
                    lower.pop();
                } else {
                    break;
                }
            }
            lower.push(idx);
        }
        let mut upper: Vec<usize> = Vec::with_capacity(order.len());
        for &idx in order.iter().rev() {
            while upper.len() >= 2 {
                let a = points[upper[upper.len() - 2]];
                let b = points[upper[upper.len() - 1]];
                let c = points[idx];
                if FExactPredicates::orient2d(a, b, c) <= 0.0 {
                    upper.pop();
                } else {
                    break;
                }
            }
            upper.push(idx);
        }
        lower.pop();
        upper.pop();
        lower.extend(upper);
        if lower.len() < 3 {
            self.dimension = 1;
            return false;
        }
        self.dimension = 2;
        self.hull_indices = lower;
        true
    }
}
