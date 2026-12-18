use ue_core::transform::{FQuat, FTransform};
use ue_engine::audio_volume::AAudioVolume;
use ue_engine::post_process_volume::FVolumeBounds;
use ue_engine::sound_attenuation::{
    EAirAbsorptionMethod, EAttenuationDistanceModel, EAttenuationShape, ENaturalSoundFalloffMode,
    FSoundAttenuationSettings,
};
use umg::{EWidgetSpace, UWidgetComponent};

/// Verify distance attenuation curves, shapes, and air absorption filter mapping.
fn sound_attenuation_curves() {
    let origin = FTransform::identity();
    let linear = FSoundAttenuationSettings {
        attenuation_shape_extents: [100.0, 0.0, 0.0],
        falloff_distance: 400.0,
        ..FSoundAttenuationSettings::default()
    };
    assert_eq!(linear.evaluate(origin, [50.0, 0.0, 0.0], 1.0), 1.0);
    assert!((linear.evaluate(origin, [300.0, 0.0, 0.0], 1.0) - 0.5).abs() < 1e-5);
    assert_eq!(linear.evaluate(origin, [600.0, 0.0, 0.0], 1.0), 0.0);

    let natural_hold = FSoundAttenuationSettings {
        distance_algorithm: EAttenuationDistanceModel::NaturalSound,
        falloff_mode: ENaturalSoundFalloffMode::Hold,
        db_attenuation_at_max: -20.0,
        attenuation_shape_extents: [0.0; 3],
        falloff_distance: 100.0,
        ..FSoundAttenuationSettings::default()
    };
    assert!((natural_hold.evaluate(origin, [200.0, 0.0, 0.0], 1.0) - 0.1).abs() < 1e-4);

    let natural_silent = FSoundAttenuationSettings {
        falloff_mode: ENaturalSoundFalloffMode::Silent,
        ..natural_hold.clone()
    };
    assert_eq!(natural_silent.evaluate(origin, [100.0, 0.0, 0.0], 1.0), 0.0);
}

/// Verify oriented box, capsule, cone shapes, and LPF absorption response.
fn sound_shapes_and_lpf() {
    let rotated = FTransform {
        translation: [100.0, 0.0, 0.0],
        rotation: FQuat::from_rotator([0.0, 90.0, 0.0]),
        scale: [1.0; 3],
    };
    let box_att = FSoundAttenuationSettings {
        attenuation_shape: EAttenuationShape::Box,
        attenuation_shape_extents: [200.0, 50.0, 50.0],
        falloff_distance: 100.0,
        ..FSoundAttenuationSettings::default()
    };
    assert_eq!(box_att.evaluate(rotated, [100.0, 180.0, 0.0], 1.0), 1.0);
    assert!((box_att.evaluate(rotated, [100.0, 250.0, 0.0], 1.0) - 0.5).abs() < 1e-4);

    let capsule_att = FSoundAttenuationSettings {
        attenuation_shape: EAttenuationShape::Capsule,
        attenuation_shape_extents: [150.0, 50.0, 0.0],
        falloff_distance: 100.0,
        ..FSoundAttenuationSettings::default()
    };
    assert_eq!(
        capsule_att.evaluate(FTransform::identity(), [0.0, 0.0, 120.0], 1.0),
        1.0
    );

    let lpf = FSoundAttenuationSettings {
        attenuate_with_lpf: true,
        absorption_method: EAirAbsorptionMethod::Linear,
        lpf_radius_min: 200.0,
        lpf_radius_max: 1000.0,
        lpf_frequency_at_min: 20000.0,
        lpf_frequency_at_max: 5000.0,
        enable_log_frequency_scaling: true,
        ..FSoundAttenuationSettings::default()
    };
    assert_eq!(lpf.air_absorption_lowpass(100.0), 20000.0);
    assert_eq!(lpf.air_absorption_lowpass(1500.0), 5000.0);
    assert!((lpf.air_absorption_lowpass(600.0) - 10000.0).abs() < 1.0);
}

/// Verify audio volume priority selection and oriented bounds containment.
fn audio_volume_selection() {
    let bounds = FVolumeBounds {
        center: [0.0; 3],
        orientation: FQuat([0.0, 0.0, 0.0, 1.0]),
        extent: [200.0, 200.0, 200.0],
        size: 64.0e6,
    };
    let volumes = vec![
        AAudioVolume {
            label: "Low".into(),
            priority: 1.0,
            bounds: Some(bounds.clone()),
            ..AAudioVolume::default()
        },
        AAudioVolume {
            label: "High".into(),
            priority: 5.0,
            bounds: Some(bounds.clone()),
            ..AAudioVolume::default()
        },
        AAudioVolume {
            label: "Disabled".into(),
            enabled: false,
            priority: 10.0,
            bounds: Some(bounds),
            ..AAudioVolume::default()
        },
    ];
    let hit = AAudioVolume::select_at(&volumes, [50.0, 0.0, 0.0]);
    assert_eq!(hit.map(|v| v.label.as_str()), Some("High"));
    assert!(AAudioVolume::select_at(&volumes, [300.0, 0.0, 0.0]).is_none());
}

/// Verify WidgetComponent planar quad generation, pivot offset, and hit coordinate round-trip.
fn widget_component_quad_and_hit() -> Result<(), String> {
    let comp = UWidgetComponent {
        draw_size: [1400, 1024],
        pivot: [0.0, 0.0],
        world_transform: FTransform {
            translation: [10.0, 20.0, 30.0],
            rotation: FQuat::from_rotator([0.0, 90.0, 0.0]),
            scale: [1.0; 3],
        },
        ..UWidgetComponent::default()
    };
    let (center, extent) = comp.local_bounds();
    assert_eq!(center, [0.5, -700.0, -512.0]);
    assert_eq!(extent, [1.0, 700.0, 512.0]);
    let corners = comp
        .world_quad_corners()
        .ok_or("Missing planar quad corners")?;
    let uvs = corners.map(|p| comp.local_hit_location(p));
    assert!((uvs[0][0] - 0.0).abs() < 1e-6 && (uvs[0][1] - 0.0).abs() < 1e-6);
    assert!((uvs[2][0] - 1400.0).abs() < 1e-6 && (uvs[2][1] - 1024.0).abs() < 1e-6);

    let screen = UWidgetComponent {
        space: EWidgetSpace::Screen,
        ..comp
    };
    assert!(screen.world_quad_corners().is_none());
    Ok(())
}

/// Run fast offline checks for SoundAttenuation, AudioVolume, and WidgetComponent.
pub fn run() -> Result<(), String> {
    sound_attenuation_curves();
    sound_shapes_and_lpf();
    audio_volume_selection();
    widget_component_quad_and_hit()
}
