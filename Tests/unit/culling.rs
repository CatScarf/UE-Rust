use renderer::ray_tracing_instance_culling::FRayTracingInstanceCulling;
use ue_engine::{AActor, FSceneView, directional_light::UDirectionalLightComponent};

/// Read packed mask words exactly as the ray shader addresses them.
fn masks(view: &FSceneView, actors: &[&AActor], lights: &[UDirectionalLightComponent]) -> Vec<u32> {
    let bins = FRayTracingInstanceCulling::build(view, (64, 32), actors, lights);
    let mut data = render_core::FShaderParameters::default();
    bins.upload(&mut data);
    assert_eq!(bins.row_count() * 16, data.bytes().len());
    data.bytes()[16..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| u32::from_le_bytes(*v))
        .collect()
}

/// Cover disjoint tiles, a box crossing the eye, packed word boundaries and reverse shadows.
pub fn run() {
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 64, 32), 0., 0., 1.);
    view.origin = [0.; 3];
    view.center = [32., 16.];
    view.focal = 32.;
    let actor = |x, y| AActor {
        label: String::new(),
        location: [x, y, 0.],
        size: [2.; 3],
        visible: true,
    };
    let left = actor(-16., 32.);
    let right = actor(16., 32.);
    let crossing = actor(0., 0.);
    let rear = actor(0., -10.);
    let edge = actor(1.5, 0.);
    let outside = actor(-8., 0.);
    let clipped = masks(&view, &[&edge, &outside, &crossing], &[]);
    assert_eq!(clipped[0], 4);
    assert_eq!(clipped[4], 5);
    let mut all = [&rear; 129];
    all[0] = &left;
    all[31] = &right;
    all[32] = &crossing;
    all[127] = &left;
    all[128] = &right;
    let bits = masks(&view, &all, &[]);
    assert_eq!(
        bits,
        [1, 1, 0, 1 << 31, 0, 0, 0, 0, 1 << 31, 1, 0, 0, 1, 0, 0, 0]
    );
    let Ok(mut light) = UDirectionalLightComponent::from_fields(
        &[],
        0,
        ue_core::transform::FQuat::from_rotator([0.; 3]),
    ) else {
        panic!("Default directional light failed")
    };
    light.direction = [1., 0., 0.];
    light.cast_shadows = true;
    let bits = masks(&view, &[&left, &right], std::slice::from_ref(&light));
    assert_eq!(bits[8], 3);
    assert_eq!(bits[12], 2);
    assert_eq!(bits[16], 3);
    assert_eq!(bits[20], 2);
    let offscreen = actor(256., 32.);
    let separated = actor(16., 38.);
    let casters = [&left, &offscreen, &separated];
    let projected = masks(&view, &casters, std::slice::from_ref(&light));
    assert_eq!(projected[8], 3);
    assert_eq!(projected[20], 7);
    assert_eq!(projected[24], 6);
    light.direction = [-1., 0., 0.];
    let reversed = masks(&view, &[&left, &right], std::slice::from_ref(&light));
    assert_eq!(reversed[16], 1);
    assert_eq!(reversed[20], 3);
    let mut cache = renderer::scene_view_state::FInstanceCullingHistory::default();
    let mut check = |camera: &FSceneView,
                     size,
                     actors: &[&AActor],
                     light: &UDirectionalLightComponent,
                     expected| {
        let lights = std::slice::from_ref(light);
        let (cached, reused) = cache.update(camera, size, actors, lights);
        assert_eq!(reused, expected);
        let fresh = FRayTracingInstanceCulling::build(camera, size, actors, lights);
        let bytes = |bins: &FRayTracingInstanceCulling| {
            let mut data = render_core::FShaderParameters::default();
            bins.upload(&mut data);
            data.bytes().to_vec()
        };
        assert_eq!(bytes(cached), bytes(&fresh));
    };
    let size = (64, 32);
    check(&view, size, &casters, &light, false);
    view.selected = Some(0);
    check(&view, size, &casters, &light, true);
    view.origin[0] += 0.5;
    check(&view, size, &casters, &light, false);
    view.right[0] = -view.right[0];
    check(&view, size, &casters, &light, false);
    light.direction = [1., 0., 0.];
    check(&view, size, &casters, &light, false);
    light.cast_shadows = false;
    check(&view, size, &casters, &light, false);
    check(
        &view,
        size,
        &[&right, &offscreen, &separated],
        &light,
        false,
    );
    check(&view, size, &[&right], &light, false);
    check(&view, (96, 32), &[&right], &light, false);
    check(&view, (96, 32), &[&right], &light, true);
    view.origin[0] = 0.;
    view.right[0] = -view.right[0];
    view.parallel = true;
    view.focal = 1.;
    assert_eq!(masks(&view, &[&rear], &[]), [1, 0, 0, 0, 1, 0, 0, 0]);
}
