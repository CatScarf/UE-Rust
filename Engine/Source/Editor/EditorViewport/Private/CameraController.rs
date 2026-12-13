#[path = "EditorViewportCameraSpeedSettings.rs"]
mod speed;
pub use speed::FEditorViewportCameraSpeedSettings;

#[derive(Default)]
pub struct FEditorCameraController {
    held: [bool; 6],
    velocity: [f32; 3],
}

impl FEditorCameraController {
    /// Track independent opposing inputs without relying on keyboard repetition.
    pub fn key(&mut self, key: usize, pressed: bool) -> bool {
        let Some(slot) = b"WSDAEQ".iter().position(|&code| usize::from(code) == key) else {
            return false;
        };
        self.held[slot] = pressed;
        true
    }

    /// Stop flight on capture loss and discard stale key transitions.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Request another frame only while moving or applying directional input.
    pub fn active(&self) -> bool {
        self.velocity != [0.; 3] || self.held.as_chunks::<2>().0.iter().any(|[a, b]| a != b)
    }

    /// Integrate local forward and lateral impulses with a world-space elevation input.
    pub fn step(
        &mut self,
        forward: [f32; 3],
        right: [f32; 3],
        elapsed: f32,
        speed: f32,
    ) -> [f32; 3] {
        if !elapsed.is_finite() || elapsed <= 0. || !speed.is_finite() {
            return [0.; 3];
        }
        let dt = elapsed.min(0.15);
        let axis = |i: usize| f32::from(self.held[i]) - f32::from(self.held[i + 1]);
        let mut direction: [f32; 3] =
            std::array::from_fn(|i| axis(0) * forward[i] + axis(2) * right[i]);
        direction[2] += axis(4);
        let damping = 1. - (10. * dt).min(0.75);
        for (v, input) in self.velocity.iter_mut().zip(direction) {
            *v = (*v + input * 20000. * speed * dt) * damping;
        }
        if self.velocity.iter().map(|v| v * v).sum::<f32>() < 1e-8 {
            self.velocity = [0.; 3];
        }
        self.velocity.map(|v| v * dt)
    }
}
