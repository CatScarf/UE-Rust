use std::time::Duration;

#[derive(Default)]
pub struct FStatUnitData {
    pub enabled: bool,
    averages: Option<[f64; 3]>,
}

impl FStatUnitData {
    /// Start each enabled interval with fresh timing data.
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        self.averages = None;
    }

    /// Smooth submitted frame, scene preparation and direct queue durations in milliseconds.
    pub fn record(&mut self, frame: Duration, draw: Duration, gpu: Duration) {
        if !self.enabled {
            return;
        }
        let values = [frame, draw, gpu].map(|v| v.as_secs_f64() * 1000.);
        let averages = self.averages.get_or_insert(values);
        for (average, sample) in averages.iter_mut().zip(values) {
            *average = 0.9 * *average + 0.1 * sample;
        }
    }

    /// Present only counters measured by the current viewport renderer.
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, f64, u32)> {
        self.averages
            .into_iter()
            .flat_map(|values| ["Frame", "Draw", "GPU Time"].into_iter().zip(values))
            .map(|(name, value)| {
                let color = if value > 50. {
                    0xe96d63
                } else if value > 33.9 {
                    0xf4ba70
                } else {
                    0x7fca9f
                };
                (name, value, color)
            })
    }
}
