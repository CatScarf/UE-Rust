use core_uobject::package::{FPackage, FPackageFileSummary, Table};
use core_uobject::property::FPropertyTag;
use core_uobject::resource::{FNameMap, FObjectImport};
use std::collections::BTreeMap;
use std::sync::Arc;
use ue_core::transform::FQuat;
use ue_engine::post_process_volume::{
    APostProcessVolume, EPostProcessTextureOverride, FPostProcessOverrides, FVolumeBounds,
};
use ue_engine::{EViewModeIndex, FPostProcessSettings, FPostProcessTexture2D, FSceneView};

/// Construct one typed serialized property tag for post-process override decoding tests.
fn make_tag<'a>(name: &str, ty: &str, flags: u8, data: &'a [u8]) -> FPropertyTag<'a> {
    FPropertyTag {
        name: name.to_owned(),
        types: vec![ty.to_owned()],
        index: 0,
        flags,
        data,
    }
}

/// Build an FLinearColor RGBA payload from four channel floats.
fn color4_bytes(rgba: [f32; 4]) -> [u8; 16] {
    let mut out = [0; 16];
    for (slot, c) in out.as_chunks_mut::<4>().0.iter_mut().zip(rgba) {
        *slot = c.to_le_bytes();
    }
    out
}

/// Build a minimal package carrying temperature enum names and two texture imports.
fn synthetic_pp_package() -> FPackage {
    let empty = Table {
        count: 0,
        offset: 0,
    };
    FPackage {
        summary: FPackageFileSummary {
            ue4: 522,
            ue5: 1018,
            fortnite_main: None,
            custom_versions: Vec::new(),
            name: "/Game/PPTest".into(),
            flags: 0,
            flags_offset: 0,
            header: 0,
            thumbnails: 0,
            asset_registry: 0,
            bulk_data_start: 0,
            soft_object_paths: empty,
            names: empty,
            imports: empty,
            exports: empty,
        },
        names: FNameMap(vec![
            "None".into(),
            "ETemperatureMethod::TEMP_ColorTemperature".into(),
            "ETemperatureMethod::TEMP_WhiteBalance".into(),
        ]),
        imports: [
            ("Texture2D", "/Engine/MapTemplates/lut/LUT_Night"),
            ("Texture2D", "/Engine/MapTemplates/T_ScreenDirt02_w"),
        ]
        .iter()
        .map(|(class_name, pkg)| FObjectImport {
            class_package: "/Script/Engine".into(),
            class_name: (*class_name).to_owned(),
            name: "Tex".into(),
            outer: 0,
            package: (*pkg).to_owned(),
            optional: false,
        })
        .collect(),
        exports: Vec::new(),
    }
}

/// Build a minimal loaded 2D post-process texture fixture for GPU binding tests.
fn fake_pp_texture(digest: u64, extent: [u32; 2], srgb: bool) -> FPostProcessTexture2D {
    FPostProcessTexture2D {
        digest,
        extent,
        srgb,
        rgba: Arc::from([255, 128, 64, 255]),
    }
}

/// Verify UAsset deserialization of Batch 5A white balance, grading LUT, fringe, and dirt fields.
fn check_override_decoding() -> Result<(), String> {
    let pkg = synthetic_pp_package();
    let mut temp_name = [0; 8];
    temp_name[..4].copy_from_slice(&1u32.to_le_bytes());
    let white_temp = 9967.893f32.to_le_bytes();
    let white_tint = 0.027523f32.to_le_bytes();
    let scene_tint = color4_bytes([0.7913, 0.9473, 1.0, 1.0]);
    let fringe = 5.0f32.to_le_bytes();
    let start = 0.2f32.to_le_bytes();
    let dirt_int = 500.0f32.to_le_bytes();
    let dirt_tint = color4_bytes([0.5, 0.3489, 0.2558, 1.0]);
    let lut_ref = (-1i32).to_le_bytes();
    let dirt_ref = (-2i32).to_le_bytes();
    let tags = [
        make_tag("bOverride_TemperatureType", "BoolProperty", 16, &[]),
        make_tag("TemperatureType", "ByteProperty", 0, &temp_name),
        make_tag("bOverride_WhiteTemp", "BoolProperty", 16, &[]),
        make_tag("WhiteTemp", "FloatProperty", 0, &white_temp),
        make_tag("bOverride_WhiteTint", "BoolProperty", 16, &[]),
        make_tag("WhiteTint", "FloatProperty", 0, &white_tint),
        make_tag("bOverride_SceneColorTint", "BoolProperty", 16, &[]),
        make_tag("SceneColorTint", "StructProperty", 0, &scene_tint),
        make_tag("bOverride_ColorGradingIntensity", "BoolProperty", 16, &[]),
        make_tag("bOverride_ColorGradingLUT", "BoolProperty", 16, &[]),
        make_tag("ColorGradingLUT", "ObjectProperty", 0, &lut_ref),
        make_tag("bOverride_SceneFringeIntensity", "BoolProperty", 16, &[]),
        make_tag("SceneFringeIntensity", "FloatProperty", 0, &fringe),
        make_tag(
            "bOverride_ChromaticAberrationStartOffset",
            "BoolProperty",
            16,
            &[],
        ),
        make_tag("ChromaticAberrationStartOffset", "FloatProperty", 0, &start),
        make_tag("bOverride_BloomDirtMask", "BoolProperty", 16, &[]),
        make_tag("BloomDirtMask", "ObjectProperty", 0, &dirt_ref),
        make_tag("bOverride_BloomDirtMaskIntensity", "BoolProperty", 16, &[]),
        make_tag("BloomDirtMaskIntensity", "FloatProperty", 0, &dirt_int),
        make_tag("bOverride_BloomDirtMaskTint", "BoolProperty", 16, &[]),
        make_tag("BloomDirtMaskTint", "StructProperty", 0, &dirt_tint),
    ];
    let ov = FPostProcessOverrides::read(&pkg, &tags)?;
    assert_eq!(ov.is_temperature_white_balance, Some(false));
    assert_eq!(ov.white_temp, Some(9967.893));
    assert_eq!(ov.white_tint, Some(0.027523));
    assert_eq!(ov.scene_color_tint, Some([0.7913, 0.9473, 1.0]));
    assert_eq!(ov.color_grading_intensity, Some(1.0));
    assert_eq!(ov.scene_fringe_intensity, Some(5.0));
    assert_eq!(ov.chromatic_aberration_start_offset, Some(0.2));
    assert_eq!(ov.bloom_dirt_mask_intensity, Some(500.0));
    assert_eq!(ov.bloom_dirt_mask_tint, Some([0.5, 0.3489, 0.2558]));
    assert!(matches!(
        ov.color_grading_lut,
        Some(EPostProcessTextureOverride::Package(ref p))
            if p == "/Engine/MapTemplates/lut/LUT_Night"
    ));
    assert!(matches!(
        ov.bloom_dirt_mask,
        Some(EPostProcessTextureOverride::Package(ref p))
            if p == "/Engine/MapTemplates/T_ScreenDirt02_w"
    ));
    let cleared = FPostProcessOverrides::read(
        &pkg,
        &[make_tag(
            "bOverride_ColorGradingLUT",
            "BoolProperty",
            16,
            &[],
        )],
    )?;
    assert!(matches!(
        cleared.color_grading_lut,
        Some(EPostProcessTextureOverride::Clear)
    ));
    Ok(())
}

/// Verify priority sorting, blending, explicit clear overrides, and RHI parameter packing.
pub fn controls() -> Result<(), String> {
    let mut settings = FPostProcessSettings::default();
    assert!(settings.is_temperature_white_balance);
    assert_eq!(settings.white_temp, 6500.);
    assert_eq!(settings.scene_color_tint, [1.; 3]);
    assert_eq!(settings.color_grading_intensity, 1.);
    assert!(settings.color_grading_lut.is_none());
    assert!(settings.bloom_dirt_mask.is_none());
    assert_eq!(settings.bloom_dirt_mask_tint, [0.5; 3]);
    check_override_decoding()?;

    let lut = fake_pp_texture(0x1234, [256, 16], false);
    let dirt = fake_pp_texture(0x5678, [2048, 1024], true);
    let low = APostProcessVolume {
        priority: 1.,
        unbound: true,
        overrides: FPostProcessOverrides {
            is_temperature_white_balance: Some(false),
            white_temp: Some(8000.),
            white_tint: Some(0.05),
            scene_color_tint: Some([0.6, 0.8, 1.0]),
            color_grading_intensity: Some(0.75),
            color_grading_lut: Some(EPostProcessTextureOverride::Loaded(lut)),
            scene_fringe_intensity: Some(5.),
            chromatic_aberration_start_offset: Some(0.2),
            bloom_intensity: Some(2.),
            bloom_dirt_mask: Some(EPostProcessTextureOverride::Loaded(dirt)),
            bloom_dirt_mask_intensity: Some(10.),
            bloom_dirt_mask_tint: Some([0.4, 0.2, 0.1]),
            ..Default::default()
        },
        ..Default::default()
    };
    let high = APostProcessVolume {
        priority: 2.,
        bounds: Some(FVolumeBounds {
            center: [0.; 3],
            orientation: FQuat([0., 0., 0., 1.]),
            extent: [100.; 3],
            size: 1000.,
        }),
        overrides: FPostProcessOverrides {
            color_grading_lut: Some(EPostProcessTextureOverride::Clear),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut volumes = [&high, &low];
    volumes.sort_by(|a, b| a.compare(b));
    assert_eq!(volumes[0].priority, 1.);

    low.apply([0.; 3], &mut settings);
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 1280, 720), 0., 0., 1.);
    view.mode = EViewModeIndex::Lit;
    view.post_process = settings.clone();
    let q = ue_engine::scalability::FQualityLevels::default();
    let p = renderer::eye_adaptation::parameters(&view, true, q)
        .ok_or("Missing eye adaptation parameters")?;
    assert_eq!(p.color_correction.white_balance, [8000., 0.05, 0., 0.75]);
    assert_eq!(p.color_correction.grading_lut, [1., 0., 0., 0.]);
    assert_eq!(p.color_grading_lut, Some(0x1234));
    assert_eq!(p.scene_color_tint, [0.6, 0.8, 1.0]);
    let mul = 0.05 / 0.8;
    assert!((p.chromatic_aberration[0] - 0.007 * (611.3 - 464.3) * mul).abs() < 1e-6);
    assert!((p.chromatic_aberration[1] - 0.007 * (549.1 - 464.3) * mul).abs() < 1e-6);
    assert!((p.chromatic_aberration[2] - 0.2).abs() < 1e-6);
    assert_eq!(p.bloom_dirt_mask, Some(0x5678));
    assert!((p.bloom_dirt_mask_tint[0] - 2.0).abs() < 1e-6);
    assert!((p.bloom_dirt_mask_tint[1] - 1.0).abs() < 1e-6);
    assert!((p.bloom_dirt_mask_tint[2] - 0.5).abs() < 1e-6);

    high.apply([0.; 3], &mut settings);
    assert!(settings.color_grading_lut.is_none());
    view.post_process = settings;
    let cleared = renderer::eye_adaptation::parameters(&view, true, q)
        .ok_or("Missing eye adaptation parameters after LUT clear")?;
    assert_eq!(cleared.color_correction.grading_lut[0], 0.);
    assert_eq!(cleared.color_correction.white_balance[3], 0.);
    Ok(())
}

/// Exercise mounted UE6 white-balance/3D-LUT shader extraction and 2D engine textures.
pub fn engine_assets() -> Result<(), String> {
    let Some(root) = std::env::var_os("UE_ENGINE_DIR").map(std::path::PathBuf::from) else {
        return Ok(());
    };
    let read_shader = |rel: &str| {
        std::fs::read(root.join("Shaders/Private").join(rel))
            .map_err(|e| format!("Read engine shader {rel}: {e}"))
    };
    let filmic = shader_compiler_common::minifier::filmic_lut(
        &read_shader("ACES/ACESCommon.ush")?,
        &read_shader("TonemapCommon.ush")?,
        &read_shader("PostProcessCommon.ush")?,
        &read_shader("PostProcessCombineLUTs.usf")?,
        &read_shader("PostProcessTonemap.usf")?,
    )?;
    let hlsl = std::str::from_utf8(&filmic).map_err(|e| format!("Decode filmic HLSL: {e}"))?;
    for symbol in [
        "xyY_2_XYZ",
        "ChromaticAdaptation",
        "PlanckianLocusChromaticity",
        "D_IlluminantChromaticity",
        "PlanckianIsothermal",
        "WhiteBalance",
        "UnwrappedTexture3DSample",
    ] {
        if !hlsl.contains(symbol) {
            return Err(format!("Missing extracted filmic helper {symbol}"));
        }
    }
    let mut ov = FPostProcessOverrides {
        color_grading_lut: Some(EPostProcessTextureOverride::Package(
            "/Engine/MapTemplates/lut/LUT_Night".into(),
        )),
        bloom_dirt_mask: Some(EPostProcessTextureOverride::Package(
            "/Engine/MapTemplates/T_ScreenDirt02_w".into(),
        )),
        ..Default::default()
    };
    let mut cache = BTreeMap::new();
    ov.resolve_textures(&mut cache, &|pkg| {
        Ok(pkg
            .strip_prefix("/Engine/")
            .map(|rel| root.join("Content").join(format!("{rel}.uasset"))))
    })?;
    let Some(EPostProcessTextureOverride::Loaded(lut)) = ov.color_grading_lut else {
        return Err("LUT_Night failed to decode".into());
    };
    assert_eq!(lut.extent, [256, 16]);
    assert!(!lut.srgb);
    let Some(EPostProcessTextureOverride::Loaded(dirt)) = ov.bloom_dirt_mask else {
        return Err("T_ScreenDirt02_w failed to decode".into());
    };
    assert_eq!(dirt.extent, [2048, 1024]);
    assert!(dirt.srgb);
    Ok(())
}
