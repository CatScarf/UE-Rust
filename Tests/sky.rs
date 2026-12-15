use core_uobject::property::FPropertyTag;
use ue_core::transform::FQuat;
use ue_engine::directional_light::UDirectionalLightComponent;
use ue_engine::sky_atmosphere::USkyAtmosphereComponent;

/// Build the same authored sun and atmosphere for component and renderer checks.
pub fn components() -> (UDirectionalLightComponent, USkyAtmosphereComponent) {
    let rotation = FQuat::from_rotator([-90., 12., 0.]);
    let field = |name: &str, kind: &str, data: &'static [u8]| FPropertyTag {
        name: name.into(),
        types: vec![kind.into()],
        flags: 0,
        index: 0,
        data,
    };
    let mut color = field("LightColor", "StructProperty", &[0, 128, 255, 255]);
    color.types.push("Color".into());
    let fields = [
        color,
        field("CastShadows", "BoolProperty", &[]),
        field("Intensity", "FloatProperty", &[0, 0, 192, 64]),
        field("IndirectLightingIntensity", "FloatProperty", &[0, 0, 0, 63]),
        field("DynamicShadowCascades", "IntProperty", &[3, 0, 0, 0]),
        field(
            "CascadeDistributionExponent",
            "FloatProperty",
            &[0, 0, 0, 64],
        ),
    ];
    let Ok(sun) = UDirectionalLightComponent::from_fields(&fields, 1, rotation) else {
        panic!("Valid light rejected");
    };
    let sky_fields = [
        field("bVisible", "BoolProperty", &[]),
        field("RayleighScatteringScale", "FloatProperty", &[0, 0, 0, 63]),
    ];
    let Ok(sky) = ue_engine::sky_atmosphere::USkyAtmosphereComponent::from_fields(&sky_fields, 2)
    else {
        panic!("Valid sky rejected")
    };
    (sun, sky)
}

/// Exercise optical table generation, binding and independent view and capture invalidation.
pub fn view_cache() {
    let (sun, sky) = components();
    let Ok(mut light) = ue_engine::sky_light::USkyLightComponent::from_fields(&[], 0) else {
        panic!("Sky light unavailable");
    };
    let mut camera = ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 64, 64), 0., 0., 1.);
    camera.origin = [0.; 3];
    let mut state = renderer::sky_atmosphere::FSkyAtmosphereViewState::default();
    let proxy = renderer::sky_atmosphere::FSkyAtmosphereSceneProxy {
        sky: &sky,
        sun: &sun,
    };
    let initial = state.update(&proxy, &camera, 3, Some((&light, 0.)));
    assert!(!initial.reused_view && !initial.reused_capture);
    let mut inputs = rhi::FRHISceneLayout::default();
    initial.bind(&mut inputs);
    assert_eq!(inputs.external_images.len(), 2);
    for table in &inputs.external_images {
        assert_eq!(
            table.texels.len(),
            (table.extent[0] * table.extent[1]) as usize
        );
        assert!(
            table
                .texels
                .iter()
                .flatten()
                .all(|v| v.is_finite() && *v >= 0.)
        );
    }
    let first = initial.table.bytes().to_vec();
    camera.origin[2] = 100.;
    let nearby = state.update(&proxy, &camera, 3, Some((&light, 0.)));
    assert!(nearby.reused_view && nearby.reused_capture);
    assert_eq!(nearby.table.bytes(), first);
    camera.origin[2] = 101.;
    let moved = state.update(&proxy, &camera, 3, Some((&light, 0.)));
    assert!(!moved.reused_view && moved.reused_capture);
    assert_ne!(moved.table.bytes(), first);
    light.intensity += 1.;
    let relit = state.update(&proxy, &camera, 3, Some((&light, 0.)));
    assert!(relit.reused_view && !relit.reused_capture);
    let inactive = state.update(&proxy, &camera, 2, Some((&light, 0.)));
    assert!(!inactive.reused_view && !inactive.reused_capture);
    assert_eq!(inactive.irradiance.coefficients, [[0.; 3]; 9]);
}
