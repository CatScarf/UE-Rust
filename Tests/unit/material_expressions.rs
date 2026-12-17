use core_uobject::package::{FPackage, FPackageFileSummary, Table};
use core_uobject::resource::{FNameMap, FObjectExport, FObjectImport};
use ue_engine::material_compiler::{
    EBlendMode, FHLSLMaterialTranslator, FMaterialCompiler, FMaterialProgram,
};

/// Emit one modern UAsset property tag for synthetic material compilation tests.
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

/// Encode one ExpressionInput struct linking an output pin of a source export.
fn pin_input(field: u32, struct_prop: u32, struct_type: u32, expr_index: u8) -> Vec<u8> {
    let len = if struct_type == 5 { 56 } else { 36 };
    let mut raw = vec![0; len];
    raw[0] = expr_index;
    prop_tag(field, &[(struct_prop, 1), (struct_type, 0)], &raw)
}

/// Verify HLSL lowering of SkyLight, View, Cross, Distance, Fmod, If, Sign and Length ops.
fn translator_expressions() -> Result<(), String> {
    let mut program = FMaterialProgram {
        blend: EBlendMode::Opaque,
        world_space_normal: true,
        instructions: vec![
            [1., 0., 0., 0.],
            [47., 0., 0., 0.],
            [45., 0., 1., 0.],
            [51., 0., 0., 0.],
            [54., 2., 3., 0.],
            [55., 4., 1., 3.],
            [56., 1., 3., 0.],
            [57., 5., 6., 0.],
            [58., 5., 7., 0.],
            [60., 8., 2., 0.],
            [61., 8., 0., 0.],
            [62., 10., 0., 0.],
        ],
        color: 9,
        normal_output: Some(10),
        ambient_occlusion: Some(11),
        roughness: 0.5,
        metallic: 0.,
        specular: 0.5,
        ..Default::default()
    };
    let Some(deferred) = FHLSLMaterialTranslator::gbuffer(&program, 3)? else {
        return Err("Missing deferred HLSL output".into());
    };
    for token in [
        "SkyLightCubemap.SampleLevel(",
        "fmod(",
        "cross(",
        "sign(",
        "length(",
        "min(",
        "max(",
        "ResolvedView.Origin",
        "Parameters.Position.rgb",
    ] {
        assert!(deferred.expressions.contains(token), "Missing {token}");
    }
    assert!(deferred.sky_light && deferred.vertex_color);
    let Some(card) = FHLSLMaterialTranslator::gbuffer(&program, 6)? else {
        return Err("Missing card capture HLSL output".into());
    };
    assert!(!card.sky_light && card.expressions.contains("float3 r9=float3(0,0,0);"));
    program.instructions.push([63., 0., 0., 0.]);
    assert!(FHLSLMaterialTranslator::gbuffer(&program, 3).is_err());
    Ok(())
}
/// Compile a synthetic legacy material asset from export descriptors.
fn compile_legacy_nodes(
    pkg: &mut FPackage,
    nodes: Vec<(i32, bool, Vec<u8>)>,
) -> Result<FMaterialProgram, String> {
    pkg.exports.clear();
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
    FMaterialCompiler::compile(&bytes, pkg, &[], &deny)
}

/// Construct a synthetic modern material package with WPO test names and imports.
fn wpo_package() -> FPackage {
    let names = [
        "None",
        "EditorOnlyData",
        "ObjectProperty",
        "WorldPositionOffset",
        "StructProperty",
        "VectorMaterialInput",
        "ExpressionInput",
        "Input",
        "TransformSourceType",
        "ByteProperty",
        "EMaterialVectorCoordTransformSource",
        "TRANSFORMSOURCE_View",
        "TransformType",
        "EMaterialVectorCoordTransform",
        "TRANSFORM_World",
        "Constant",
        "LinearColor",
        "A",
        "B",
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
            name: "/Game/WpoTest".into(),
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
            "Material",
            "MaterialEditorOnlyData",
            "MaterialExpressionTransform",
            "MaterialExpressionConstant3Vector",
            "MaterialExpressionTime",
            "MaterialExpressionMultiply",
        ]
        .iter()
        .map(|name| FObjectImport {
            class_package: "/Script/CoreUObject".into(),
            class_name: "Class".into(),
            name: (*name).to_owned(),
            outer: 0,
            package: "/Script/Engine".into(),
            optional: false,
        })
        .collect(),
        exports: Vec::new(),
    }
}

/// Build WPO packages verifying view-dependent GPU HLSL vs CPU time key paths.
fn vertex_shader_hlsl() -> Result<(), String> {
    let mut pkg = wpo_package();
    let mat = prop_tag(1, &[(2, 0)], &2i32.to_le_bytes());
    let ed = pin_input(3, 4, 5, 3);
    let mut xform = pin_input(7, 4, 6, 4);
    xform.extend(prop_tag(8, &[(9, 1), (10, 0)], &11u64.to_le_bytes()));
    xform.extend(prop_tag(12, &[(9, 1), (13, 0)], &14u64.to_le_bytes()));
    let c3 = prop_tag(15, &[(4, 1), (16, 0)], &1f32.to_le_bytes().repeat(4));
    let prog = compile_legacy_nodes(
        &mut pkg,
        vec![
            (-1, true, mat.clone()),
            (-2, false, ed.clone()),
            (-3, false, xform),
            (-4, false, c3.clone()),
        ],
    )?;
    assert_eq!(prog.instructions[prog.color], [0., 0., 0., 0.]);
    let vs = prog.vertex_shader.as_ref().ok_or("Missing vertex shader")?;
    assert!(vs.view_dependent() && !vs.is_dynamic() && vs.time_key([0.25, 0.]).is_none());
    let hlsl = vs.hlsl()?.ok_or("Missing view-dependent HLSL output")?;
    for tok in [
        "Transform[1][0].xyz",
        "ViewRight",
        "ObjectCenter",
        "Transform[0]",
    ] {
        assert!(hlsl.contains(tok), "Vertex HLSL missing {tok}");
    }
    let mul = [pin_input(17, 4, 6, 4), pin_input(18, 4, 6, 5)].concat();
    let time_prog = compile_legacy_nodes(
        &mut pkg,
        vec![
            (-1, true, mat),
            (-2, false, ed),
            (-6, false, mul),
            (-4, false, c3),
            (-5, false, Vec::new()),
        ],
    )?;
    let anim = time_prog.vertex_shader.as_ref().ok_or("Missing anim VS")?;
    assert!(anim.is_dynamic() && !anim.view_dependent() && anim.hlsl()?.is_none());
    assert_ne!(anim.time_key([0., 0.]), anim.time_key([0.25, 0.]));
    Ok(())
}
/// Run M1.4 material expression and view-dependent vertex shader compiler checks.
pub fn run() -> Result<(), String> {
    translator_expressions()?;
    vertex_shader_hlsl()
}
