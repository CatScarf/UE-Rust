use crate::dsp::{SMALL_NUMBER, lerp};

/// A piecewise linear curve evaluated on two-dimensional points.
#[derive(Clone, Default)]
pub struct FLinearCurve {
    points: Vec<[f32; 2]>,
}

impl FLinearCurve {
    /// Create a curve from a list of points, sorted by increasing domain.
    pub fn from_points(points: Vec<[f32; 2]>) -> Self {
        let mut curve = Self { points };
        curve.sort();
        curve
    }

    /// Replace the curve points and sort them by increasing domain.
    pub fn set_curve_points(&mut self, points: Vec<[f32; 2]>) {
        self.points = points;
        self.sort();
    }

    /// Remove all points from the curve.
    pub fn clear_points(&mut self) {
        self.points.clear();
    }

    /// Return the number of curve points.
    pub fn num(&self) -> usize {
        self.points.len()
    }

    /// Add one point and keep the points sorted.
    pub fn add_point(&mut self, point: [f32; 2]) {
        self.points.push(point);
        self.sort();
    }

    /// Append multiple points and keep the points sorted.
    pub fn add_points(&mut self, points: &[[f32; 2]]) {
        self.points.extend_from_slice(points);
        self.sort();
    }

    /// Return the curve points in sorted order.
    pub fn get_curve_points(&self) -> &[[f32; 2]] {
        &self.points
    }

    /// Sort the points by ascending domain value.
    fn sort(&mut self) {
        self.points.sort_by(|left, right| {
            left[0]
                .partial_cmp(&right[0])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    /// Evaluate the curve at a domain value, clamping at both ends.
    pub fn eval(&self, domain: f32, out_value: &mut f32) -> bool {
        if self.points.is_empty() {
            return false;
        }
        if domain <= self.points[0][0] {
            *out_value = self.points[0][1];
            return true;
        }
        let last = self.points.len() - 1;
        if domain >= self.points[last][0] {
            *out_value = self.points[last][1];
            return true;
        }
        let index = self.points.partition_point(|point| point[0] <= domain);
        if index <= self.points.len() && index >= 1 {
            let prev = self.points[index - 1];
            let curr = self.points[index];
            let alpha = (domain - prev[0]) / (curr[0] - prev[0]).max(SMALL_NUMBER);
            *out_value = lerp(prev[1], curr[1], alpha);
            return true;
        }
        false
    }
}
