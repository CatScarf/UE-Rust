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
    let mut plan = FLumenCardRenderer::first_capture(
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
        let [[left, top], [right, bottom]] = page.capture_rect;
        let pixel = [
            (left + right) as f32 * 0.5,
            (top + bottom) as f32 * 0.5,
            center[2] as f32,
            1.,
        ];
        let inverse = page.sv_position_to_translated_world();
        for (axis, world) in transform.translation.iter().enumerate() {
            let delta = pixel
                .iter()
                .zip(inverse)
                .map(|(v, row)| v * row[axis])
                .sum::<f32>();
            if (page.view_origin[axis] + f64::from(delta) - world).abs() > 1e-4 {
                return Err(format!(
                    "Card center did not survive the viewport inverse on axis {axis}"
                ));
            }
        }
        if center[0].abs() > 1e-6 || center[1].abs() > 1e-6 || (center[2] - 0.5).abs() > 1e-6 {
            return Err(format!("Wrong card projection {center:?}"));
        }
    }
    let view = ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 64, 64), 0., 0., 1.);
    for (spacing, expected) in [(4, 8), (2, 2)] {
        let params = rhi::FRHIRadiosityParameters {
            probe_spacing: spacing,
            hemisphere_resolution: 4,
            max_trace_distance: 20000.,
        };
        let layout = params
            .layout([128, 256])
            .map_err(|e| format!("Plan probe atlas: {e}"))?;
        let active = layout
            .dispatch_capacity(2)
            .map_err(|e| format!("Size tile queue: {e}"))?;
        let word = params
            .sampling_word(2)
            .map_err(|e| format!("Encode tile schedule: {e}"))?;
        if active != expected
            || layout.history != [16, 32]
            || layout.rays != [512 / spacing, 1024 / spacing]
            || 1 << (word & 3) != spacing
            || (word >> 2) & 31 != 4
            || word >> 7 != 2
        {
            return Err(format!(
                "Inconsistent probe layout {layout:?} and sampling word {word:#x}"
            ));
        }
    }
    let camera = renderer::lumen_scene_lighting::FLumenViewOrigin::new(&view);
    let mut lighting = renderer::lumen_scene_lighting::FLumenSceneLighting::default();
    lighting
        .build_update_lists(&plan, std::slice::from_ref(&mesh), &[camera], 1., false)
        .map_err(|e| format!("Schedule plane lighting: {e}"))?;
    if lighting.direct_tiles != [0, 1]
        || lighting.indirect_tiles != [0, 1]
        || lighting
            .contexts
            .iter()
            .any(|context| context.pages != [0, 1])
    {
        return Err(format!(
            "Unexpected plane lighting tiles {:?}",
            lighting.direct_tiles
        ));
    }
    plan.advance(std::slice::from_ref(&mesh))
        .map_err(|e| format!("Refresh captured plane: {e}"))?;
    if plan.pages.len() != 2 || plan.resident_pages() != 2 || plan.atlas.free_pages() != 1023 {
        return Err("Refresh replaced the resident plane pages".into());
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
