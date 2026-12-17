use crate::ray_tracing_instance_culling::FRayTracingInstanceCulling;
use ue_engine::{AActor, FSceneView, directional_light::UDirectionalLightComponent};

#[derive(PartialEq)]
struct Projection {
    size: (u32, u32),
    center: [f32; 2],
    focal: [f32; 2],
    near_clip_plane: f32,
    parallel: bool,
    basis: [[f32; 3]; 4],
}

struct History {
    projection: Projection,
    bounds: Vec<[[f32; 3]; 2]>,
    suns: Vec<([f32; 3], bool)>,
    masks: FRayTracingInstanceCulling,
}

#[derive(Default)]
pub struct FSceneViewState {
    frame_index: u32,
    pub(crate) global_distance_field:
        crate::global_distance_field::FPersistentGlobalDistanceFieldData,
    field_map: Option<Box<str>>,
    field_revision: u64,
    pub(crate) distance_field_scene_data:
        Option<Box<crate::distance_field_object_management::FDistanceFieldSceneData>>,
    pub(crate) prev_frame_view_info: Option<FPreviousViewInfo>,
    pub(crate) surface_cache: Option<crate::lumen_mesh_cards::FLumenSceneFrameTemporaries>,
    pub ray_scene: crate::ray_tracing_scene::FRayTracingScene,
    pub(crate) probes: crate::lumen_screen_probe_gather::FScreenProbeGatherTemporalState,
    pub culling: FInstanceCullingHistory,
    pub atmosphere: crate::sky_atmosphere::FSkyAtmosphereViewState,
}

#[derive(Default)]
pub struct FInstanceCullingHistory {
    previous: Option<History>,
}

impl FInstanceCullingHistory {
    /// Reuse masks only when camera, ordered visible bounds and shadow directions still match.
    pub fn update(
        &mut self,
        view: &FSceneView,
        size: (u32, u32),
        actors: &[&AActor],
        lights: &[UDirectionalLightComponent],
    ) -> (&FRayTracingInstanceCulling, bool) {
        let projection = Projection {
            size,
            center: view.center,
            focal: [view.focal, view.focal_y()],
            near_clip_plane: view.near_clip_plane,
            parallel: view.parallel,
            basis: [view.origin, view.forward, view.right, view.up],
        };
        let bounds = actors.iter().map(|a| [a.location, a.size]);
        let suns = lights.iter().map(|l| (l.direction, l.cast_shadows));
        let reuse = self.previous.as_ref().is_some_and(|state| {
            state.projection == projection
                && state.bounds.iter().copied().eq(bounds.clone())
                && state.suns.iter().copied().eq(suns.clone())
        });
        if !reuse {
            self.previous = None;
        }
        let state = self.previous.get_or_insert_with(|| History {
            projection,
            bounds: bounds.collect(),
            suns: suns.collect(),
            masks: FRayTracingInstanceCulling::build(view, size, actors, lights),
        });
        (&state.masks, reuse)
    }
}

/// Preserve the submitted camera independently of transient render target allocations.
#[derive(Clone, Copy, Debug)]
pub struct FPreviousViewInfo {
    pub(crate) origin: [f64; 3],
    pub(crate) axes: [[f64; 3]; 3],
    pub(crate) matrices: ue_engine::FViewMatrices,
    pub(crate) last_render_time: f32,
}

impl FPreviousViewInfo {
    /// Capture the view matrix columns before constructing jittered raster projections.
    pub fn capture(view: &FSceneView, real_time: f32) -> Self {
        Self {
            origin: view.origin.map(f64::from),
            axes: view.view_axes(),
            matrices: view.history_projection(),
            last_render_time: real_time,
        }
    }

    /// Compare cameras in a common world after a world-origin rebase.
    pub(crate) fn apply_world_offset(&mut self, offset: [f64; 3]) {
        for (coordinate, delta) in self.origin.iter_mut().zip(offset) {
            *coordinate += delta;
        }
    }
}
impl FSceneViewState {
    /// Expose only resident software tracing resources after scene preparation completes.
    pub fn distance_fields(
        &self,
    ) -> Option<&crate::distance_field_object_management::FDistanceFieldSceneData> {
        self.distance_field_scene_data.as_deref()
    }

    /// Invalidate clipmap residency when switching worlds in the same editor viewport.
    /// Invalidate clipmap residency when switching worlds in the same editor viewport.
    pub(crate) fn distance_field_scene(
        &mut self,
        map: Option<&str>,
    ) -> crate::global_distance_field::FGlobalDistanceFieldSceneId {
        if self.field_map.as_deref() != map {
            self.field_map = map.map(Box::from);
            self.field_revision = self.field_revision.wrapping_add(1);
        }
        crate::global_distance_field::FGlobalDistanceFieldSceneId(self.field_revision)
    }

    /// Advance the view sequence before shader setup unless histories are read-only.
    pub(crate) fn next_frame_index(&self, view: &FSceneView) -> u32 {
        self.frame_index
            .wrapping_add(u32::from(!view.state_prev_view_info_is_read_only))
    }

    /// Publish a new previous view only when this camera owns persistent history.
    pub(crate) fn commit_view(&mut self, view: &FSceneView, real_time: f32) {
        if !view.state_prev_view_info_is_read_only {
            self.frame_index = self.next_frame_index(view);
            self.prev_frame_view_info = Some(FPreviousViewInfo::capture(view, real_time));
        }
    }
}
