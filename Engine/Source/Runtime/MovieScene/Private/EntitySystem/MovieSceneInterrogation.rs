use crate::movie_scene_channel::FFrameTime;

/// ECS-based offline track interrogator matching UE 6 FSystemInterrogator.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FSystemInterrogator {
    pub interrogation_times: Vec<FFrameTime>,
    pub evaluated_outputs: Vec<f64>,
}

impl FSystemInterrogator {
    /// Queue a sample time for interrogation and return its sample index.
    pub fn interrogate_time(&mut self, time: FFrameTime) -> usize {
        let idx = self.interrogation_times.len();
        self.interrogation_times.push(time);
        idx
    }

    /// Evaluate all queued interrogation times through `evaluator` and store results.
    pub fn update<F>(&mut self, mut evaluator: F) -> &[f64]
    where
        F: FnMut(FFrameTime) -> f64,
    {
        self.evaluated_outputs = self
            .interrogation_times
            .iter()
            .map(|&t| evaluator(t))
            .collect();
        &self.evaluated_outputs
    }

    /// Reset queued times and results.
    pub fn reset(&mut self) {
        self.interrogation_times.clear();
        self.evaluated_outputs.clear();
    }
}
