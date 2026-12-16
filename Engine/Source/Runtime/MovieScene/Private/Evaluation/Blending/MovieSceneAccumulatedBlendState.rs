/// Weighted absolute/additive/relative scalar accumulator matching UE 6 TBlendableTokenStack.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieSceneAccumulatedBlendState {
    pub absolute_total: f64,
    pub absolute_weight: f64,
    pub additive_total: f64,
    pub relative_total: f64,
    pub additive_from_base_total: f64,
}

impl FMovieSceneAccumulatedBlendState {
    /// Accumulate a weighted absolute value.
    pub fn add_absolute(&mut self, value: f64, weight: f64) {
        self.absolute_total += value * weight;
        self.absolute_weight += weight;
    }

    /// Accumulate a weighted additive delta.
    pub fn add_additive(&mut self, delta: f64, weight: f64) {
        self.additive_total += delta * weight;
    }

    /// Accumulate a weighted relative offset.
    pub fn add_relative(&mut self, offset: f64, weight: f64) {
        self.relative_total += offset * weight;
    }

    /// Resolve final blended value given pre-animation `initial_value`.
    pub fn resolve(&self, initial_value: f64) -> f64 {
        let base = if self.absolute_weight > 0.0 {
            if self.absolute_weight < 1.0 {
                self.absolute_total + initial_value * (1.0 - self.absolute_weight)
            } else {
                self.absolute_total / self.absolute_weight
            }
        } else {
            initial_value
        };
        base + self.additive_total + self.relative_total + self.additive_from_base_total
    }
}
