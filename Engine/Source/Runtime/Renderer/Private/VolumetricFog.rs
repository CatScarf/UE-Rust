use rhi::{FRHIFogParameters, FRHIVolumetricFog};
use ue_engine::{FSceneView, UWorld, height_fog::UExponentialHeightFogComponent};

/// Find the same visible height layer for the scene upload and the primary fog pass.
pub(super) fn visible<'a>(
    world: &'a UWorld,
    view: &FSceneView,
) -> Option<(&'a UExponentialHeightFogComponent, f32)> {
    let partition = world.partition.as_ref().filter(|_| view.fog)?;
    let layer = partition
        .fogs
        .iter()
        .find(|f| f.should_render() && !view.hidden(world, f.owner))?;
    Some((
        layer,
        partition.transforms.get(layer.owner)?.translation[2] as f32,
    ))
}

/// Solve the logarithmic depth transform at the near boundary and the far plane of the volume.
pub fn grid_z(near: f32, far: f32, slices: u32, scale: f32) -> Option<[f32; 3]> {
    let n = f64::from(near) + 9.5;
    let f = f64::from(far);
    if n >= f || scale <= 0. || slices == 0 {
        return None;
    }
    let offset = (f - n * (f64::from(slices) / f64::from(scale)).exp2()) / (f - n);
    let result = [((1. - offset) / n) as f32, offset as f32, scale];
    result.iter().all(|x| x.is_finite()).then_some(result)
}

/// Resolve volume coverage from the component and the active shadow scalability group.
pub fn volume_parameters(
    layer: &UExponentialHeightFogComponent,
    size: [u32; 2],
    near: f32,
    settings: ue_engine::scalability::FVolumetricFogSettings,
) -> Option<FRHIVolumetricFog> {
    if !settings.enabled
        || !layer.volumetric
        || !layer.render_in_main_pass
        || !layer.should_render()
    {
        return None;
    }
    let layout = crate::froxel_grid_utils::FFroxelGrid::new(
        size,
        settings.grid_pixel_size,
        settings.grid_size_z,
        2048,
    )?;
    let far = (layer.volume_start + layer.distance).max(0.);
    let z_params = grid_z(
        near.max(layer.volume_start),
        far,
        layout.size[2],
        settings.depth_distribution_scale(),
    )?;
    Some(FRHIVolumetricFog {
        grid: layout.size,
        z_params,
        pixel_size: layout.pixel_size,
        start_distance: layer.volume_start,
        distance: far,
        uv_max: layout.uv_max_for_sampling(size),
        filtering_quality: settings.filtering_quality,
        jitter: settings.jitter && settings.temporal_reprojection,
        temporal_reprojection: settings.temporal_reprojection,
        history_weight: settings.history_weight(),
        history_miss_supersample_count: settings.history_miss_supersample_count,
        upsample_jitter: settings.upsample_jitter(),
        fade_inverse: if layer.near_fade > 0. {
            layer.near_fade.recip()
        } else {
            100000000.
        },
        albedo: layer.albedo,
        extinction: layer.extinction.max(0.),
        emissive: layer.emissive.map(|c| (c * (1. / 10000.)).max(0.)),
        phase: layer.phase_g,
    })
}

/// Map the active quality group to the primary view.
pub(super) fn parameters(
    world: &UWorld,
    view: &FSceneView,
    size: [u32; 2],
    near: f32,
    settings: ue_engine::scalability::FVolumetricFogSettings,
) -> Option<FRHIFogParameters> {
    let (layer, _) = visible(world, view)?;
    if !layer.render_in_main_pass {
        return None;
    }
    let mut volume = volume_parameters(layer, size, near, settings);
    if let Some(v) = &mut volume
        && (!view.realtime_update || view.camera_cut || view.state_prev_view_info_is_read_only)
    {
        v.history_weight = 0.;
    }
    Some(FRHIFogParameters { volume })
}
