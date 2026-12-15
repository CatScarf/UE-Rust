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
        .find(|f| f.visible && !view.hidden(world, f.owner) && f.density > 0. && f.opacity > 0.)?;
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

/// Map the Epic quality froxel grid to the active primary resolution.
pub(super) fn parameters(
    world: &UWorld,
    view: &FSceneView,
    size: [u32; 2],
    near: f32,
) -> Option<FRHIFogParameters> {
    let (layer, _) = visible(world, view)?;
    let pixel_size = 8;
    let slices = 128;
    let volume = grid_z(near.max(layer.volume_start), layer.distance, slices, 32.)
        .filter(|_| layer.volumetric)
        .map(|z_params| FRHIVolumetricFog {
            grid: [
                size[0].div_ceil(pixel_size),
                size[1].div_ceil(pixel_size),
                slices,
            ],
            z_params,
            pixel_size,
            distance: layer.distance,
            fade_inverse: layer.near_fade.max(0.0001).recip(),
            albedo: layer.albedo,
            extinction: layer.extinction,
            emissive: layer.emissive,
            phase: layer.phase_g,
        });
    Some(FRHIFogParameters { volume })
}
