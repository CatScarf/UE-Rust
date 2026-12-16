use crate::lumen_scene_rendering::FLumenGlobalLightingState;
use rhi::{FRHIBasePass, FRHIIndexedGeometry, FRHIMaterialShader, FRHIProbeHistory};
use std::sync::{Arc, Weak};
use ue_engine::FSceneView;

/// Select the HZB permutation and encode the dispatch controls without narrowing depth thresholds.
pub(super) fn screen_trace_parameters(
    settings: ue_engine::scalability::FScreenProbeTraceSettings,
) -> rhi::FRHIScreenProbeTraceParameters {
    let traversal = if settings.enabled && settings.iterations > 0 {
        1 | (u32::from(settings.full_resolution) << 1)
            | (u32::from(settings.skip_foliage) << 2)
            | (u32::from(settings.skip_hair) << 3)
            | (u32::from(settings.skip_unlit) << 4)
            | (settings.iterations << 5)
            | (settings.certainty_steps << 17)
            | (settings.minimum_occupancy << 25)
    } else {
        0
    };
    rhi::FRHIScreenProbeTraceParameters {
        traversal,
        relative_depth_thickness: settings.thickness.to_bits(),
        history_depth_test_relative_thickness: settings.history_thickness.to_bits(),
        hair_bias: settings.hair_bias.to_bits(),
        relative_speed_threshold: settings.relative_speed.to_bits(),
    }
}

/// Fit the bordered directional atlas and its adaptive rows within the D3D12 texture limit.
pub(super) fn resolution(
    view: &FSceneView,
    settings: ue_engine::scalability::FQualityLevels,
    extent: [u32; 2],
) -> rhi::ERHIProbeResolution {
    use rhi::ERHIProbeResolution;
    let quality = view.post_process.lumen_final_gather_quality.max(0.);
    let requested = (quality.sqrt() * settings.octahedron_resolution as f32).clamp(4., 16.) as u32;
    let directions = requested.next_power_of_two();
    let spacing = settings.downsample_factor / if quality >= 6. { 2 } else { 1 };
    let extent = extent[0].max(extent[1].saturating_add(extent[1] / 2));
    let min_spacing = extent.saturating_mul(directions + 2).div_ceil(16384);
    let spacing = spacing.max(min_spacing).clamp(4, 64).next_power_of_two();
    match (directions, spacing) {
        (4, 16) => ERHIProbeResolution::Low,
        (8, 16) => ERHIProbeResolution::Standard,
        (16, 16) => ERHIProbeResolution::High,
        (16, 8) => ERHIProbeResolution::Dense,
        _ => ERHIProbeResolution::Custom {
            directions: directions as u8,
            spacing: spacing as u8,
        },
    }
}

struct FProbeFrame {
    geometry: Weak<FRHIIndexedGeometry>,
    materials: Vec<Weak<FRHIMaterialShader>>,
    extent: [u32; 2],
    matrices: ue_engine::FViewMatrices,
    origin: [f32; 3],
    pixel_aspect: f32,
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
        let origin = view.origin;
        Self {
            geometry: Arc::downgrade(&pass.geometry),
            materials,
            origin,
            matrices: view.history_projection(),
            extent: view.primary_extent(),
            pixel_aspect: view.focal_y() / view.focal,
            rect: pass.rect,
        }
    }
}

#[derive(Default)]
pub(crate) struct FScreenProbeGatherTemporalState {
    previous: Option<FProbeFrame>,
    lighting: FLumenGlobalLightingState,
    pending_lighting: FLumenGlobalLightingState,
    sky: Vec<u8>,
    pending_sky: Vec<u8>,
    material_code: Vec<u8>,
    pending_code: Vec<u8>,
}

impl FScreenProbeGatherTemporalState {
    /// Track sky capture inputs separately from the global lighting change threshold.
    pub(crate) fn begin(&mut self, lighting: FLumenGlobalLightingState, sky: &[u8]) {
        self.pending_lighting = lighting;
        self.pending_sky.clear();
        self.pending_sky.extend_from_slice(sky);
    }

    /// Include the fog and irradiance data used to generate the reflection environment.
    pub(crate) fn append_sky(&mut self, rows: &[u8]) {
        self.pending_sky.extend_from_slice(rows);
    }

    /// Reject changes to material programs even if their shader objects were shared.
    pub(crate) fn materials(&mut self, code: &[u8]) {
        self.pending_code.clear();
        self.pending_code.extend_from_slice(code);
    }

    /// Preserve the previous world grid independently of screen-space receiver validity.
    pub(crate) fn radiance_cache_history(
        &self,
        view: &FSceneView,
        extent: f32,
    ) -> Option<rhi::FRHIRadianceCacheHistory> {
        let previous = self.previous.as_ref()?;
        let prior = std::array::from_fn(|axis| {
            f64::from(previous.origin[axis]) + view.origin_offset_this_frame[axis]
        });
        Some(rhi::FRHIRadianceCacheHistory::reproject(
            prior,
            view.origin.map(f64::from),
            extent,
            self.pending_lighting.propagates_change(self.lighting),
        ))
    }

    /// Reproject unchanged geometry while allowing local lights and shadow frusta to move.
    pub(crate) fn update(
        &mut self,
        view: &FSceneView,
        pass: Option<&FRHIBasePass>,
    ) -> Option<FRHIProbeHistory> {
        let Some(pass) = pass else {
            if !view.state_prev_view_info_is_read_only {
                self.previous = None;
            }
            return None;
        };
        let previous = self.previous.take();
        let projection = previous
            .as_ref()
            .filter(|frame| {
                self.material_code == self.pending_code
                    && frame.pixel_aspect == view.focal_y() / view.focal
                    && frame.matches(pass, view.primary_extent())
            })
            .map(|frame| {
                let origin = std::array::from_fn(|i| {
                    (f64::from(frame.origin[i]) + view.origin_offset_this_frame[i]) as f32
                });
                let matrix = view
                    .history_projection()
                    .clip_to_prev_clip(&frame.matrices, view.origin_offset_this_frame);
                FRHIProbeHistory {
                    clip_to_prev_clip: rhi::FRHIClipToPrevClip::from_matrix(matrix, origin),
                    propagate_global_lighting_change: self
                        .pending_lighting
                        .propagates_change(self.lighting),
                    recapture_sky: self.sky != self.pending_sky,
                }
            });
        if view.state_prev_view_info_is_read_only {
            self.previous = previous;
            return projection;
        }
        let materials = previous.map(|frame| frame.materials).unwrap_or_default();
        self.previous = Some(FProbeFrame::capture(view, pass, materials));
        self.lighting = self.pending_lighting;
        std::mem::swap(&mut self.material_code, &mut self.pending_code);
        std::mem::swap(&mut self.sky, &mut self.pending_sky);
        projection
    }

    /// Drop the camera transform if the associated atlas never reached the GPU.
    pub(crate) fn invalidate(&mut self) {
        self.previous = None;
    }
}
