use rhi::{FRHIBasePass, FRHIIndexedGeometry, FRHIMaterialShader, FRHIProbeHistory};
use std::sync::{Arc, Weak};
use ue_engine::FSceneView;

/// Select a power-of-two octahedron and halve the tile size for cinematic gathers.
pub(super) fn resolution(view: &FSceneView) -> rhi::ERHIProbeResolution {
    use rhi::ERHIProbeResolution;
    let quality = view.post_process.lumen_final_gather_quality.max(0.);
    let directions = (quality.sqrt() * 8.).clamp(4., 16.) as u32;
    match directions.next_power_of_two() {
        4 => ERHIProbeResolution::Low,
        8 => ERHIProbeResolution::Standard,
        _ if quality >= 6. => ERHIProbeResolution::Dense,
        _ => ERHIProbeResolution::High,
    }
}

struct FProbeFrame {
    geometry: Weak<FRHIIndexedGeometry>,
    materials: Vec<Weak<FRHIMaterialShader>>,
    projection: FRHIProbeHistory,
    extent: [u32; 2],
    rect: [u32; 4],
}

impl FProbeFrame {
    /// Match immutable streams and material bindings, including off-screen emitters.
    fn matches(&self, pass: &FRHIBasePass, extent: [u32; 2]) -> bool {
        self.extent == extent
            && self.rect == pass.rect
            && self.geometry.as_ptr() == Arc::as_ptr(&pass.geometry)
            && self.materials.len() == pass.sections.len()
            && self
                .materials
                .iter()
                .zip(&pass.sections)
                .all(|(previous, section)| {
                    section
                        .pixel_shader
                        .as_ref()
                        .is_some_and(|shader| previous.as_ptr() == Arc::as_ptr(shader))
                })
    }

    /// Save a view-relative pixel projection without retaining the GPU resources.
    fn capture(
        view: &FSceneView,
        pass: &FRHIBasePass,
        mut materials: Vec<Weak<FRHIMaterialShader>>,
    ) -> Self {
        materials.clear();
        materials.extend(
            pass.sections
                .iter()
                .filter_map(|s| s.pixel_shader.as_ref().map(Arc::downgrade)),
        );
        let row = |[x, y, z]: [f32; 3], w| [x, y, z, w];
        let center = view.center;
        let min = view.rect.min;
        let projection = FRHIProbeHistory {
            rows: [
                row(view.origin, view.focal),
                row(view.right, center[0] - min.x as f32),
                row(view.up, center[1] - min.y as f32),
                row(view.forward, 1.),
            ],
        };
        Self {
            geometry: Arc::downgrade(&pass.geometry),
            materials,
            projection,
            extent: view.primary_extent(),
            rect: pass.rect,
        }
    }
}

#[derive(Default)]
pub(crate) struct FScreenProbeGatherTemporalState {
    previous: Option<FProbeFrame>,
    lighting: Vec<u8>,
    pending: Vec<u8>,
}

impl FScreenProbeGatherTemporalState {
    /// Start the key with the sky, fog and packed spherical harmonics.
    pub(crate) fn begin(&mut self, sky: &[u8]) {
        self.pending.clear();
        self.pending.extend_from_slice(sky);
    }

    /// Include the exact light and material inputs without camera-specific culling masks.
    pub(crate) fn append(&mut self, rows: &[u8]) {
        self.pending.extend_from_slice(rows);
    }

    /// Return the previous projection only when the raw radiance still represents this scene.
    pub(crate) fn update(
        &mut self,
        view: &FSceneView,
        pass: Option<&FRHIBasePass>,
    ) -> Option<FRHIProbeHistory> {
        let previous = self.previous.take();
        let pass = pass?;
        let projection = previous
            .as_ref()
            .filter(|frame| {
                self.lighting == self.pending && frame.matches(pass, view.primary_extent())
            })
            .map(|frame| frame.projection);
        let materials = previous.map(|frame| frame.materials).unwrap_or_default();
        self.previous = Some(FProbeFrame::capture(view, pass, materials));
        std::mem::swap(&mut self.lighting, &mut self.pending);
        projection
    }

    /// Drop the camera transform if the associated atlas never reached the GPU.
    pub(crate) fn invalidate(&mut self) {
        self.previous = None;
    }
}
