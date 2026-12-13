use core_uobject::property::FPropertyTag;
use ue_core::{color::FLinearColor, transform::FQuat};
use ue_engine::directional_light::UDirectionalLightComponent;

/// Check the component basis, inherited flags, packed color and temperature response.
pub fn component() {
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
    ];
    let Ok(mut sun) = UDirectionalLightComponent::from_fields(&fields, 1, rotation) else {
        panic!("Valid light rejected");
    };
    assert!(!sun.cast_shadows);
    assert!((sun.direction[2] - 1.).abs() < 1e-6);
    let [r, g, b] = sun.irradiance();
    assert_eq!([r, b], [6., 0.]);
    assert!((g - 1.29516).abs() < 0.001);
    sun.use_temperature = true;
    sun.temperature = 2000.;
    assert!(sun.irradiance()[0] > r);
    sun.visible = false;
    assert_eq!(sun.irradiance(), [0.; 3]);
    let [r, g, b, _] = FLinearColor::from_temperature(6500.).0;
    assert!((r - 1.043).abs() < 0.01 && (g - 0.984).abs() < 0.01 && (b - 1.035).abs() < 0.01);
    let bad = field("Intensity", "FloatProperty", &[0, 0, 128, 127]);
    assert!(UDirectionalLightComponent::from_fields(&[bad], 0, rotation).is_err());
}
