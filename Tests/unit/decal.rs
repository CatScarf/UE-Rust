use core_uobject::package::{FPackage, FPackageFileSummary, Table};
use core_uobject::property::FPropertyTag;
use core_uobject::resource::{FNameMap, FObjectExport, FObjectImport};
use ue_core::transform::{FQuat, FTransform};
use ue_engine::decal_component::UDecalComponent;
use ue_engine::decal_scene_proxy::FDecalSceneProxy;
use ue_engine::material_compiler::FMaterialProgram;
use ue_engine::material_compiler::{
    EBlendMode, EDecalBlendMode, EMaterialDomain, FHLSLMaterialTranslator, FMaterialCompiler,
};
use ue_engine::primitive_component::UPrimitiveComponent;
use ue_engine::primitive_scene_proxy::FPrimitiveSceneProxy;

/// Build one synthetic serialized property tag for component flag decoding tests.
fn tag<'a>(name: &str, flags: u8, data: &'a [u8]) -> FPropertyTag<'a> {
    FPropertyTag {
        name: name.to_owned(),
        types: Vec::new(),
        index: 0,
        flags,
        data,
    }
}

/// Emit one modern UAsset property tag for synthetic decal material compilation tests.
fn prop_tag(name: u32, types: &[(u32, u32)], value: &[u8]) -> Vec<u8> {
    let mut bytes = (name as u64).to_le_bytes().to_vec();
    for &(ty, count) in types {
        bytes.extend((ty as u64).to_le_bytes());
        bytes.extend(count.to_le_bytes());
    }
    bytes.extend((value.len() as i32).to_le_bytes());
    bytes.push(0);
    bytes.extend(value);
    bytes
}

/// Encode one scalar or expression link input pointing at an earlier expression export.
fn pin_input(field: u32, struct_prop: u32, struct_type: u32, expr_index: u8) -> Vec<u8> {
    let mut raw = vec![0; if struct_type == 5 { 44 } else { 36 }];
    raw[0] = expr_index;
    prop_tag(field, &[(struct_prop, 1), (struct_type, 0)], &raw)
}

/// Build an empty-body synthetic UPackage populated with names and class imports for decals.
fn decal_package() -> FPackage {
    let names = [
        "None",
        "EditorOnlyData",
        "ObjectProperty",
        "Opacity",
        "StructProperty",
        "ScalarMaterialInput",
        "MaterialDomain",
        "ByteProperty",
        "EMaterialDomain",
        "MD_DeferredDecal",
        "DecalBlendMode",
        "EDecalBlendMode",
        "DBM_Stain",
        "ExpressionInput",
        "A",
        "B",
        "M_TestDecal",
    ];
    let empty = Table {
        count: 0,
        offset: 0,
    };
    FPackage {
        summary: FPackageFileSummary {
            ue4: 522,
            ue5: 1018,
            fortnite_main: Some(171),
            custom_versions: Vec::new(),
            name: "/Game/DecalTest".into(),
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
        names: FNameMap(names.iter().map(|s| (*s).to_owned()).collect()),
        imports: [
            ("Material", "/Script/Engine"),
            ("MaterialEditorOnlyData", "/Script/Engine"),
            ("MaterialExpressionDecalColor", "/Script/Engine"),
            ("MaterialExpressionDecalLifetimeOpacity", "/Script/Engine"),
            ("MaterialExpressionMultiply", "/Script/Engine"),
            ("M_Scorch", "/Game/Decals/M_Scorch"),
        ]
        .iter()
        .map(|(name, pkg)| FObjectImport {
            class_package: "/Script/CoreUObject".into(),
            class_name: "Class".into(),
            name: (*name).to_owned(),
            outer: 0,
            package: (*pkg).to_owned(),
            optional: false,
        })
        .collect(),
        exports: Vec::new(),
    }
}

/// Verify UDecalComponent default values, property deserialization, and box_transform scaling.
fn check_decal_component() -> Result<(), String> {
    let def = UDecalComponent::default();
    assert_eq!(def.decal_size, [128., 256., 256.]);
    assert!((def.fade_screen_size - 0.01).abs() < 1e-6);
    assert!(def.visible && !def.hidden_in_game && def.destroy_owner_after_fade);

    let pkg = decal_package();
    let mat_idx = (-6i32).to_le_bytes();
    let sort_bytes = 7i32.to_le_bytes();
    let fade_screen = 0.05f32.to_le_bytes();
    let fade_delay = 1.5f32.to_le_bytes();
    let fade_dur = 2.5f32.to_le_bytes();
    let size_v64: [u8; 24] = [64.0f64, 96.0, 48.0]
        .map(f64::to_le_bytes)
        .concat()
        .try_into()
        .map_err(|_| "Size bytes mismatch".to_owned())?;
    let color_rgba: [u8; 16] = [0.8f32, 0.4, 0.2, 0.9]
        .map(f32::to_le_bytes)
        .concat()
        .try_into()
        .map_err(|_| "Color bytes mismatch".to_owned())?;
    let fields = [
        FPropertyTag {
            types: vec!["ObjectProperty".into()],
            ..tag("DecalMaterial", 0, &mat_idx)
        },
        tag("SortOrder", 0, &sort_bytes),
        tag("FadeScreenSize", 0, &fade_screen),
        tag("FadeStartDelay", 0, &fade_delay),
        tag("FadeDuration", 0, &fade_dur),
        tag("DecalSize", 0, &size_v64),
        tag("DecalColor", 0, &color_rgba),
        tag("bDestroyOwnerAfterFade", 0, &[]),
        tag("bHiddenInGame", 16, &[]),
    ];
    let mut comp = UDecalComponent {
        world_transform: FTransform {
            rotation: FQuat::from_rotator([15., 35., -20.]),
            translation: [100., -50., 25.],
            scale: [2., 1., 0.5],
        },
        ..UDecalComponent::default()
    };
    comp.apply_fields(&pkg, &fields)?;
    assert_eq!(
        comp.decal_material.as_deref(),
        Some("/Game/Decals/M_Scorch")
    );
    assert_eq!(comp.sort_order, 7);
    assert!((comp.fade_screen_size - 0.05).abs() < 1e-6);
    assert!((comp.fade_start_delay - 1.5).abs() < 1e-6);
    assert!((comp.fade_duration - 2.5).abs() < 1e-6);
    assert_eq!(comp.decal_size, [64., 96., 48.]);
    assert_eq!(comp.decal_color, [0.8, 0.4, 0.2, 0.9]);
    assert!(!comp.destroy_owner_after_fade && comp.hidden_in_game);
    assert_eq!(comp.box_transform().scale, [128., 96., 24.]);
    Ok(())
}

/// Verify FDecalSceneProxy matrix round-trip (including negative determinant) and fade math.
fn check_decal_proxy() -> Result<(), String> {
    let mut comp = UDecalComponent {
        decal_size: [100., 200., 50.],
        fade_screen_size: 0.1,
        fade_in_start_delay: 1.,
        fade_in_duration: 2.,
        fade_start_delay: 5.,
        fade_duration: 4.,
        world_transform: FTransform {
            rotation: FQuat::from_rotator([15., 35., -20.]),
            translation: [1200., -400., 300.],
            scale: [1., 2., 0.5],
        },
        ..UDecalComponent::default()
    };
    let origin = [1000.0f32, -500.0, 250.0];
    let local = [0.25f32, -0.5, 0.75];
    for negative in [false, true] {
        comp.world_transform.scale[0] = if negative { -1. } else { 1. };
        let proxy = FDecalSceneProxy::from_component(&comp);
        assert_eq!(proxy.determinant_negative, negative);
        let fwd = proxy.box_to_translated_world(origin);
        let inv = proxy.translated_world_to_decal(origin);
        let tw = [0, 1, 2].map(|c| {
            fwd[0][c] * local[0] + fwd[1][c] * local[1] + fwd[2][c] * local[2] + fwd[3][c]
        });
        let back = [0, 1, 2]
            .map(|r| inv[r][0] * tw[0] + inv[r][1] * tw[1] + inv[r][2] * tw[2] + inv[r][3]);
        for i in 0..3 {
            assert!(
                (back[i] - local[i]).abs() < 1e-4,
                "Round-trip axis {i} mismatch (neg={negative}): {} vs {}",
                back[i],
                local[i]
            );
        }
        assert!(proxy.lifetime_opacity(0.5) == 0.);
        assert!((proxy.lifetime_opacity(2.) - 0.5).abs() < 1e-5);
        assert!((proxy.lifetime_opacity(4.) - 1.).abs() < 1e-5);
        assert!((proxy.lifetime_opacity(7.) - 0.5).abs() < 1e-5);
        assert!(proxy.lifetime_opacity(9.5) == 0.);
        assert!((proxy.screen_size_fade([1200., -400., 300.], 1.) - 1.).abs() < 1e-5);
        assert!(proxy.screen_size_fade([20000., 0., 0.], 1.) < 0.25);
    }
    Ok(())
}

/// Verify UPrimitiveComponent::receives_decals decoding, archetype inheritance, and proxy propagation.
fn check_receives_decals() -> Result<(), String> {
    assert!(UPrimitiveComponent::default().receives_decals);
    assert!(UPrimitiveComponent::mesh_defaults().receives_decals);
    let pkg = decal_package();
    let child_false = UPrimitiveComponent::from_mesh_fields(
        &pkg,
        &[FPropertyTag {
            types: vec!["BoolProperty".into()],
            ..tag("bReceivesDecals", 0, &[])
        }],
    )?;
    assert!(!child_false.receives_decals);
    let mut parent_false = child_false;
    parent_false.inherit(&UPrimitiveComponent::mesh_defaults());
    assert!(!parent_false.receives_decals);

    let mut unflagged_child = UPrimitiveComponent::mesh_defaults();
    unflagged_child.inherit(&child_false);
    assert!(!unflagged_child.receives_decals);
    let proxy = FPrimitiveSceneProxy::from(unflagged_child);
    assert!(!proxy.receives_decals);
    Ok(())
}

/// Verify decal_outputs tables, mutual exclusion between attachment 3/8, and decal HLSL opcodes.
fn check_decal_translator() -> Result<(), String> {
    let surface = FMaterialProgram {
        instructions: vec![[0., 1., 1., 1.]],
        ..Default::default()
    };
    assert!(FHLSLMaterialTranslator::gbuffer(&surface, 8)?.is_none());
    assert!(FHLSLMaterialTranslator::gbuffer(&surface, 3)?.is_some());

    let decal = |mode: EDecalBlendMode, emissive: bool| FMaterialProgram {
        domain: EMaterialDomain::DeferredDecal,
        decal_blend_mode: mode,
        emissive_output: emissive.then_some(0),
        ..Default::default()
    };
    assert_eq!(
        decal(EDecalBlendMode::Translucent, false).decal_outputs(),
        [false, true, true, true]
    );
    assert_eq!(
        decal(EDecalBlendMode::Translucent, true).decal_outputs(),
        [true, true, true, true]
    );
    assert_eq!(
        decal(EDecalBlendMode::Stain, false).decal_outputs(),
        [false, false, false, true]
    );
    assert_eq!(
        decal(EDecalBlendMode::Normal, false).decal_outputs(),
        [false, true, false, false]
    );
    assert_eq!(
        decal(EDecalBlendMode::Emissive, false).decal_outputs(),
        [true, false, false, false]
    );
    assert_eq!(
        decal(EDecalBlendMode::AlphaComposite, false).decal_outputs(),
        [false, false, true, true]
    );
    assert_eq!(
        decal(EDecalBlendMode::AmbientOcclusion, false).decal_outputs(),
        [false; 4]
    );
    assert_eq!(
        decal(EDecalBlendMode::VolumetricDistanceFunction, false).decal_outputs(),
        [false; 4]
    );

    let mut prog = FMaterialProgram {
        domain: EMaterialDomain::DeferredDecal,
        decal_blend_mode: EDecalBlendMode::Translucent,
        blend: EBlendMode::Translucent,
        instructions: vec![
            [1., 0., 0., 0.],
            [72., 0., 0., 0.],
            [73., 0., 0., 0.],
            [74., 0., 0., 0.],
            [75., 1., 0., 0.],
        ],
        dims: vec![3, 4, 1, 2, 1],
        color: 1,
        opacity_output: Some(2),
        roughness_output: Some(4),
        normal_output: Some(3),
        ..Default::default()
    };
    assert!(FHLSLMaterialTranslator::gbuffer(&prog, 3)?.is_none());
    let hlsl =
        FHLSLMaterialTranslator::gbuffer(&prog, 8)?.ok_or("Missing attachment 8 decal HLSL")?;
    for token in [
        "Parameters.DecalColor",
        "Parameters.DecalLifetimeOpacity",
        "ComputeDecalDDX(Parameters)",
        "ComputeDecalMipmapLevel(Parameters,",
        "DecalFading",
        "Out.MRT[1]",
        "Out.MRT[2]",
        "Out.MRT[3]",
    ] {
        assert!(
            hlsl.expressions.contains(token),
            "Decal HLSL missing {token}"
        );
    }
    prog.decal_blend_mode = EDecalBlendMode::Stain;
    let stain = FHLSLMaterialTranslator::gbuffer(&prog, 8)?.ok_or("Missing stain HLSL")?;
    assert!(
        stain.expressions.contains("Out.MRT[3]=float4(")
            && stain.expressions.contains("Out.MRT[1]=0;")
            && stain.expressions.contains("Out.MRT[2]=0;")
    );
    Ok(())
}

/// Verify FMaterialCompiler lowers MD_DeferredDecal blend fixups and decal expressions end-to-end.
fn check_decal_compile() -> Result<(), String> {
    let mut pkg = decal_package();
    let mut mat = prop_tag(1, &[(2, 0)], &2i32.to_le_bytes());
    mat.extend(prop_tag(6, &[(7, 1), (8, 0)], &9u64.to_le_bytes()));
    mat.extend(prop_tag(10, &[(7, 1), (11, 0)], &12u64.to_le_bytes()));
    let ed = pin_input(3, 4, 5, 5);
    let mul = [pin_input(14, 4, 13, 3), pin_input(15, 4, 13, 4)].concat();
    let nodes = [
        (-1, true, mat),
        (-2, false, ed),
        (-3, false, Vec::new()),
        (-4, false, Vec::new()),
        (-5, false, mul),
    ];
    let mut bytes = Vec::new();
    for (i, (class, asset, body)) in nodes.into_iter().enumerate() {
        let offset = bytes.len() as u64;
        bytes.push(0);
        bytes.extend(body);
        bytes.extend([0; 8]);
        let size = bytes.len() as u64 - offset;
        pkg.exports.push(FObjectExport {
            super_index: 0,
            template_index: 0,
            class,
            outer: 0,
            name: format!("Node{i}"),
            offset,
            size,
            asset,
            script: 0..size,
        });
    }
    let deny = |_: &str| Err("Unexpected package import".to_owned());
    let compiled = FMaterialCompiler::compile(&bytes, &pkg, &[], &deny)?;
    assert_eq!(compiled.domain, EMaterialDomain::DeferredDecal);
    assert_eq!(compiled.decal_blend_mode, EDecalBlendMode::Stain);
    assert_eq!(compiled.blend, EBlendMode::Modulate);
    assert!(compiled.opacity_output.is_some());
    assert!(compiled.normal_output.is_none() && compiled.roughness_output.is_none());
    Ok(())
}

/// Run all deferred decal unit tests within the fast-test timing budget.
pub fn run() -> Result<(), String> {
    check_decal_component()?;
    check_decal_proxy()?;
    check_receives_decals()?;
    check_decal_translator()?;
    check_decal_compile()
}
