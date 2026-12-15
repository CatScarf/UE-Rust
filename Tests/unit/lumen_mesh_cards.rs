use mesh_utilities::FClusteringParams;
use renderer::lumen_mesh_cards::FLumenMeshCards;
use renderer::lumen_scene::{FLumenSurfaceCacheAllocator, FLumenSurfaceMipMap};
use renderer::lumen_scene_rendering::FLumenCardRenderer;
use ue_core::transform::FTransform;

/// Project a mirrored, two-sided plane through card fitting, locked capture and mip fallback.
pub fn run() -> Result<(), String> {
    let [a, b, c, d] = [
        [-20., -20., 0.],
        [20., -20., 0.],
        [20., 20., 0.],
        [-20., 20., 0.],
    ];
    let params = FClusteringParams {
        max_lumen_mesh_cards: 12,
        min_density: 0.2,
        normal_threshold: 0.25,
    };
    let representation = params
        .build_mesh_cards(&[[a, b, c], [a, c, d]], &[true; 2])
        .map_err(|e| format!("Fit plane: {e}"))?;
    let mut transform = FTransform::identity();
    transform.scale = [-2., 1., 1.];
    transform.translation = [123456789.25, 0., 0.];
    let mesh = FLumenMeshCards::initialize(&representation.mesh_cards_build_data, transform, false)
        .ok_or("Plane cards rejected")?;
    if mesh.cards.len() != 2
        || mesh.candidate_mask(transform.translation, [0., 0., 1.], 0.) != 2
        || mesh.card_lookup[4] != 1
    {
        return Err(format!("Unexpected plane lookup {:?}", mesh.card_lookup));
    }
    let plan = FLumenCardRenderer::first_capture(
        std::slice::from_ref(&mesh),
        &[transform.translation],
        30000.,
        1.,
        1.,
    )
    .map_err(|e| format!("Capture plane: {e}"))?;
    if plan.pages.len() != 2 || plan.capture_texels != 128 || plan.atlas.free_pages() != 1023 {
        return Err(format!(
            "Unexpected plane allocations {} / {}",
            plan.pages.len(),
            plan.capture_texels
        ));
    }
    for page in &plan.pages {
        let center = page.project(transform.translation);
        if center[0].abs() > 1e-6 || center[1].abs() > 1e-6 || (center[2] - 0.5).abs() > 1e-6 {
            return Err(format!("Wrong card projection {center:?}"));
        }
    }
    let mut atlas =
        FLumenSurfaceCacheAllocator::new([2, 1]).map_err(|e| format!("Test atlas: {e}"))?;
    let mut low =
        FLumenSurfaceMipMap::new(&mesh.cards[0], 4, 3).map_err(|e| format!("Low mip: {e}"))?;
    let mut high =
        FLumenSurfaceMipMap::new(&mesh.cards[0], 8, 4).map_err(|e| format!("High mip: {e}"))?;
    low.map_page(0, &mut atlas)
        .map_err(|e| format!("Map parent: {e}"))?;
    high.map_page(1, &mut atlas)
        .map_err(|e| format!("Map detail: {e}"))?;
    high.update_fallback(&low)
        .map_err(|e| format!("Resolve detail: {e}"))?;
    let pages = high.entries();
    if pages[0].sample != low.entries()[0].sample
        || pages[1].sample.map(|s| s.page_index) != Some(5)
        || pages[0].card_uv_rect[2] <= pages[1].card_uv_rect[0]
    {
        return Err("Incorrect fallback or missing page overlap".into());
    }
    high.unmap_page(1, &mut atlas)
        .map_err(|e| format!("Release detail: {e}"))?;
    low.unmap_page(0, &mut atlas)
        .map_err(|e| format!("Release parent: {e}"))?;
    if atlas.free_pages() != 2 {
        return Err("Lumen atlas page leak".into());
    }
    Ok(())
}
