#[derive(Clone, Copy)]
pub struct FEditorViewportCameraSpeedSettings {
    current: f32,
}

impl Default for FEditorViewportCameraSpeedSettings {
    /// Start at the editor's normal movement multiplier.
    fn default() -> Self {
        Self { current: 1. }
    }
}

impl FEditorViewportCameraSpeedSettings {
    const MIN_UI: f32 = 0.33;
    const MAX_UI: f32 = 32.;

    /// Return the current multiplier independently of the slider limits.
    pub fn current(self) -> f32 {
        self.current
    }

    /// Warn when flight movement may be imperceptible.
    pub fn low_speed_warning(self) -> bool {
        self.current <= 0.01
    }

    /// Apply ten percent per notch including fractional high-resolution wheel movement.
    pub fn scroll(&mut self, steps: f32) {
        if steps.is_finite() {
            let ratio = if steps < 0. { 0.9_f32 } else { 1.1_f32 };
            self.current = (self.current * ratio.powf(steps.abs())).clamp(0.00001, 10000.);
        }
    }

    /// Convert the current multiplier into a normalized slider coordinate.
    pub fn relative_ui(self) -> f32 {
        let linear = ((self.current - Self::MIN_UI) / (Self::MAX_UI - Self::MIN_UI)).clamp(0., 1.);
        1. - (1. - linear).powi(3)
    }

    /// Change the multiplier using a position on the slider track.
    pub fn set_relative_ui(&mut self, value: f32) {
        if value.is_finite() {
            self.current = Self::MIN_UI
                + (Self::MAX_UI - Self::MIN_UI) * (1. - (1. - value.clamp(0., 1.)).cbrt());
        }
    }
}
