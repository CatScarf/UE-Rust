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
