use slate_core::Rect;
use ue_engine::{FMaterialPreview, material_input::FMaterialInputs};

#[derive(Default)]
pub struct SMaterialEditorViewport {
    pub azimuth: i32,
    pub exposure: i32,
}

impl SMaterialEditorViewport {
    /// Fit the preview below the tab and keep space for the adjustment controls.
    pub fn bounds(panel: Rect) -> Option<Rect> {
        let height = (panel.height() - 363).min(275);
        if height < 90 || panel.width() < 230 {
            return None;
        }
        Some(Rect::new(
            panel.min.x + 9,
            panel.min.y + 68,
            panel.max.x - 9,
            panel.min.y + 68 + height,
        ))
    }

    /// Turn the editor light and EV offset into the shader's directional light parameters.
    pub fn scene(&self, panel: Rect, inputs: FMaterialInputs) -> Option<FMaterialPreview> {
        let rect = Self::bounds(panel)?;
        let angle = (self.azimuth as f32 - 42.).to_radians();
        let (s, c) = angle.sin_cos();
        let light = [s * 0.8, 0.6, c * 0.8];
        Some(FMaterialPreview {
            rect,
            inputs,
            light,
            exposure: (self.exposure as f32 * 0.25).exp2(),
        })
    }
}
