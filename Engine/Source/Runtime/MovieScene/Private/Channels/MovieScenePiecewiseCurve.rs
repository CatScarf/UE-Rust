use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_interpolation::FCachedInterpolation;

/// Piecewise polynomial curve supporting exact evaluation, integration, and differentiation matching UE 6 FPiecewiseCurve.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FPiecewiseCurve {
    pub values: Vec<FCachedInterpolation>,
}

impl FPiecewiseCurve {
    /// Evaluate the piece containing `time`, clamping to boundary pieces when outside range.
    pub fn evaluate(&self, time: FFrameTime) -> Option<f64> {
        if self.values.is_empty() {
            return None;
        }
        if let Some(piece) = self.values.iter().find(|p| p.range.contains(time)) {
            return Some(piece.evaluate(time));
        }
        let t = time.as_decimal();
        if let Some(first) = self.values.first()
            && t < first.range.start.0 as f64
        {
            return Some(first.evaluate(time));
        }
        self.values.last().map(|last| last.evaluate(time))
    }

    /// Compute continuous piecewise integral matching UE 6 FPiecewiseCurve::Integral.
    pub fn integral(&self) -> Self {
        let mut out = Self::default();
        let mut offset = 0.0;
        for piece in &self.values {
            let integrated = piece.compute_integral(offset);
            offset = integrated.evaluate(FFrameTime::from_frame(piece.range.end.0));
            out.values.push(integrated);
        }
        out
    }

    /// Compute piecewise derivative matching UE 6 FPiecewiseCurve::Derivative.
    pub fn derivative(&self) -> Self {
        Self {
            values: self
                .values
                .iter()
                .map(FCachedInterpolation::compute_derivative)
                .collect(),
        }
    }

    /// Add constant `amount` to every curve piece.
    pub fn offset(&mut self, amount: f64) {
        for piece in &mut self.values {
            piece.offset(amount);
        }
    }
}
