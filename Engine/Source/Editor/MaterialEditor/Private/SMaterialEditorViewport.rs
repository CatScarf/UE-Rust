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
        let compact = panel.height() < 490;
        let controls = 5 * 26;
        let height = if compact {
            panel.height() - 172 - controls
        } else {
            (panel.height() - 259 - controls).min(275)
        };
        let top = panel.min.y + if compact { 98 } else { 68 };
        if height < 90 || panel.width() < 230 {
            return None;
        }
        Some(Rect::new(
            panel.min.x + 9,
            top,
            panel.max.x - 9,
            top + height,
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
