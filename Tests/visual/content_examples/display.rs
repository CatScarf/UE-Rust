use ue_engine::{
    FLevelViewportInfo, FPostProcessSettings, FSceneView, UWorld, mesh::FStaticMeshInstance,
};

pub(super) struct FDisplayProbe<'a> {
    renderer: &'a mut renderer::FSceneRenderer,
    camera: FLevelViewportInfo,
    settings: FPostProcessSettings,
}

impl<'a> FDisplayProbe<'a> {
    /// Frame the original glyph bounds at a fixed camera distance for all subsequent states.
    pub(super) fn new(
        mesh: &FStaticMeshInstance,
        renderer: &'a mut renderer::FSceneRenderer,
        settings: FPostProcessSettings,
    ) -> Result<Self, String> {
        let (center, size) = mesh
            .text_bounds("ValueText")
            .ok_or("Missing numeric glyph bounds")?;
        let distance = size[1].max(size[2] * 2.).max(20.);
        let camera = FLevelViewportInfo {
            cam_position: [center[0] - distance, center[1], center[2]],
            cam_rotation: [0.; 3],
        };
        Ok(Self {
            renderer,
            camera,
            settings,
        })
    }

    /// Confirm that changing a short label never uploads the entire map a second time.
    pub(super) fn draw(
        &mut self,
        world: &UWorld,
        state: &str,
        warm: bool,
    ) -> Result<Vec<u8>, String> {
        let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), 0., 0., 1.);
        view.perspective(
            FLevelViewportInfo {
                cam_position: self.camera.cam_position,
                cam_rotation: self.camera.cam_rotation,
            },
            1.,
        );
        view.grid = false;
        view.editor = false;
        view.post_process = world.post_process_settings(view.origin, self.settings.clone());
        let mut stats = renderer::FRenderTimings::default();
        let pixels = self
            .renderer
            .render_timed(
                &[view],
                world,
                (320, 180),
                &vec![0; 320 * 180 * 4],
                true,
                &mut stats,
            )
            .map_err(|e| format!("Draw {state} text: {e}"))?
            .ok_or("No display pixels")?;
        let uploads = self
            .renderer
            .backend
            .gpu_timings()
            .ok_or("No display timings")?
            .geometry_upload_bytes;
        eprintln!(
            "Welcome Timeline label {state} uploads={uploads} transient={}",
            stats.dynamic_triangles
        );
        if !stats.deferred || (warm && uploads >= 1_048_576) {
            return Err(format!(
                "Display {state} geometry upload {uploads}, {:?}",
                stats.base_pass_fallback
            ));
        }
        Ok(pixels)
    }

    /// Ignore low-amplitude temporal shading noise in the color readback.
    pub(super) fn difference(a: &[u8], b: &[u8]) -> Result<(), String> {
        let changed = a
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0.iter())
            .filter(|(x, y)| x[..3].iter().zip(&y[..3]).any(|(c, d)| c.abs_diff(*d) > 16))
            .count();
        eprintln!("Welcome Timeline display changed pixels={changed}");
        if changed < 16 {
            return Err(format!("Only {changed} visibly changed pixels"));
        }
        Ok(())
    }
}
