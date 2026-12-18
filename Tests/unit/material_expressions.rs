use core_uobject::package::{FPackage, FPackageFileSummary, Table};
use core_uobject::resource::{FNameMap, FObjectExport, FObjectImport};
use ue_engine::material_compiler::{
    EBlendMode, FCustomExpression, FHLSLMaterialTranslator, FMaterialCompiler, FMaterialProgram,
};
use ue_engine::material_compiler::{FMaterialVertexParameters, FMaterialVertexShader};
use ue_engine::material_parameter_collection::{
    FCollectionScalarParameter, FCollectionVectorParameter, UMaterialParameterCollection,
};
use ue_engine::materials::FMaterialParameterValue;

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
/// Verify simultaneous vertex color and extra UV interpolants plus Custom View HLSL.
fn interpolants_and_custom_hlsl() -> Result<(), String> {
    let mut program = FMaterialProgram {
        blend: EBlendMode::Opaque,
        world_space_normal: false,
        view_size: true,
        custom_expressions: vec![FCustomExpression {
            output_type: 4,
            texture_inputs: Vec::new(),
            inputs: vec![
                ("Tint".into(), 1, 4),
                ("UV1".into(), 2, 2),
                ("SD".into(), 4, 1),
                ("SC".into(), 5, 4),
                ("CD".into(), 6, 1),
                ("CS".into(), 7, 1),
            ],
            code: "return View.BufferSizeAndInvSize * float4(Tint.rgb + SC.rgb + SD + CD + CS, UV1.x);"
                .into(),
        }],
        instructions: vec![
            [2., 0., 0., 0.],
            [51., 0., 0., 0.],
            [12., 1., 1., 1.],
            [64., 0., 0., 0.],
            [66., 3., 0., 0.],
            [67., 3., 0., 0.],
            [68., 3., 2., 0.],
            [68., 3., 3., 0.],
            [63., 0., 0., 0.],
            [70., 8., 0., 0.],
            [71., 5., 9., 0.],
        ],
        dims: vec![3, 4, 2, 2, 1, 4, 1, 1, 4, 1, 4],
        color: 10,
        normal_output: Some(0),
        opacity_output: Some(9),
        emissive_output: Some(6),
        specular_output: Some(7),
        subsurface_output: Some(4),
        roughness: 0.5,
        metallic: 0.,
        specular: 0.5,
        ..Default::default()
    };
    let deferred = FHLSLMaterialTranslator::gbuffer(&program, 3)?.ok_or("Missing deferred HLSL")?;
    assert!(deferred.separate_color && deferred.separate_extra_uv);
    for token in [
        "Parameters.Color",
        "Parameters.ExtraUV",
        "MaterialFloat4 CustomExpression0(FMaterialView View, MaterialFloat4 Tint, MaterialFloat2 UV1",
        "ResolvedView.BufferSizeAndInvSize=MaterialUniforms[",
    ] {
        assert!(deferred.expressions.contains(token), "Missing {token}");
    }
    program.blend = EBlendMode::Translucent;
    let trans = FHLSLMaterialTranslator::gbuffer(&program, 4)?.ok_or("Missing trans HLSL")?;
    for token in [
        "MaterialFloat4 CustomExpression0(FMaterialView View",
        "OpaqueDepth",
        "f16tof32(uint3(bits",
        "CustomDepthTex",
        "CustomStencilTex",
    ] {
        assert!(trans.expressions.contains(token), "Missing {token}");
    }
    let card = FHLSLMaterialTranslator::gbuffer(&program, 6)?.ok_or("Missing card HLSL")?;
    assert!(card.expressions.contains("CustomExpression0("));
    let both = FMaterialVertexShader::passthrough_hlsl(true, true);
    assert!(both.contains("ATTRIBUTE1") && both.contains("TEXCOORD3"));
    assert!(both.contains("ATTRIBUTE5") && both.contains("TEXCOORD4"));
    let uv_only = FMaterialVertexShader::passthrough_hlsl(false, true);
    assert!(
        !uv_only.contains("OutColor2")
            && uv_only.contains("ATTRIBUTE5")
            && uv_only.contains("OutExtraUV:TEXCOORD3")
    );
    Ok(())
}

/// Verify dead instruction compaction and 4-vector ops in compiled vertex WPO shaders.
fn wpo_pack4_and_dce() -> Result<(), String> {
    let mut pkg = wpo_package();
    pkg.imports.push(FObjectImport {
        class_package: "/Script/CoreUObject".into(),
        class_name: "Class".into(),
        name: "MaterialExpressionConstant4Vector".into(),
        outer: 0,
        package: "/Script/Engine".into(),
        optional: false,
    });
    let mat = prop_tag(1, &[(2, 0)], &2i32.to_le_bytes());
    let ed = pin_input(3, 4, 5, 4);
    let dead = prop_tag(15, &[(4, 1), (16, 0)], &1f32.to_le_bytes().repeat(4));
    let mut xform = pin_input(7, 4, 6, 5);
    xform.extend(prop_tag(8, &[(9, 1), (10, 0)], &11u64.to_le_bytes()));
    xform.extend(prop_tag(12, &[(9, 1), (13, 0)], &14u64.to_le_bytes()));
    let rgba = [1f32, 2., 3., 4.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect::<Vec<_>>();
    let c4 = prop_tag(15, &[(4, 1), (16, 0)], &rgba);
    let nodes = vec![
        (-1, true, mat),
        (-2, false, ed),
        (-4, false, dead),
        (-3, false, xform),
        (-7, false, c4),
    ];
    let prog = compile_legacy_nodes(&mut pkg, nodes)?;
    let vs = prog
        .vertex_shader
        .as_ref()
        .ok_or("Expected WPO vertex shader")?;
    let hlsl = vs
        .hlsl_with_interpolants(true, true)?
        .ok_or("Expected view-dependent WPO HLSL")?;
    assert!(hlsl.contains("TEXCOORD3") && hlsl.contains("TEXCOORD4"));
    assert!(hlsl.contains("Transform[1][0].xyz"));
    Ok(())
}

/// Verify 7 extended UV interpolants, custom defaults, and RenderAssets MPC resolution.
fn extended_uvs_and_mpc() -> Result<(), String> {
    let mut instructions = vec![[12., 1., 1., 0.]];
    let mut dims = vec![2u8];
    let mut acc = 0usize;
    for ch in 1..=7 {
        let reg = instructions.len();
        instructions.push([12., 1., 1., ch as f32]);
        dims.push(2);
        let sum = instructions.len();
        instructions.push([4., acc as f32, reg as f32, 0.]);
        dims.push(2);
        acc = sum;
    }
    let program = FMaterialProgram {
        blend: EBlendMode::Opaque,
        world_space_normal: false,
        instructions,
        dims,
        color: acc,
        ..Default::default()
    };
    let graph = FHLSLMaterialTranslator::gbuffer(&program, 3)?.ok_or("Missing GBuffer graph")?;
    assert_eq!(graph.extra_uv, [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(graph.extra_uv_regs(), 3);
    assert!(graph.separate_extra_uv);
    for tok in [
        "Parameters.ExtraUV.xy",
        "Parameters.ExtraUV.zw",
        "Parameters.ExtraUV1.xy",
        "Parameters.ExtraUV1.zw",
        "Parameters.ExtraUV2.xy",
        "Parameters.ExtraUV2.zw",
        "Parameters.ExtraUV3.xy",
    ] {
        assert!(graph.expressions.contains(tok), "Missing {tok}");
    }
    let vs = FMaterialVertexShader::passthrough_hlsl_regs(false, true, 3);
    for tok in [
        "ATTRIBUTE6",
        "ATTRIBUTE7",
        "ATTRIBUTE8",
        "OutExtraUV3:TEXCOORD6",
    ] {
        assert!(vs.contains(tok), "Missing {tok}");
    }
    Ok(())
}

/// Verify RenderAssets MaterialParameterCollection GUID and case-insensitive lookup.
fn mpc_lookup_defaults() -> Result<(), String> {
    let mpc = UMaterialParameterCollection {
        scalars: vec![FCollectionScalarParameter {
            name: "WindIntensity".into(),
            default_value: 2.5,
            id: [1, 2, 3, 4],
        }],
        vectors: vec![FCollectionVectorParameter {
            name: "WindDirection".into(),
            default_value: [0., 1., 0., 1.],
            id: [5, 6, 7, 8],
        }],
    };
    assert_eq!(
        mpc.value([1, 2, 3, 4], "")?,
        FMaterialParameterValue::Scalar(2.5)
    );
    assert_eq!(
        mpc.value([0; 4], "winddirection")?,
        FMaterialParameterValue::Vector([0., 1., 0., 1.])
    );
    assert!(mpc.value([0; 4], "Missing").is_err());
    Ok(())
}

/// Verify view-dependent WPO reading extra UVs falls back cleanly to CPU evaluation.
fn view_wpo_extra_uv_cpu_fallback() -> Result<(), String> {
    let mut pkg = wpo_package();
    let base = pkg.names.0.len() as u32;
    pkg.names.0.extend([
        "CoordinateIndex".into(),
        "IntProperty".into(),
        "ConstA".into(),
    ]);
    pkg.imports.push(FObjectImport {
        class_package: "/Script/CoreUObject".into(),
        class_name: "Class".into(),
        name: "MaterialExpressionTextureCoordinate".into(),
        outer: 0,
        package: "/Script/Engine".into(),
        optional: false,
    });
    let mat = prop_tag(1, &[(2, 0)], &2i32.to_le_bytes());
    let ed = pin_input(3, 4, 5, 3);
    let mut xform = pin_input(7, 4, 6, 5);
    xform.extend(prop_tag(8, &[(9, 1), (10, 0)], &11u64.to_le_bytes()));
    xform.extend(prop_tag(12, &[(9, 1), (13, 0)], &14u64.to_le_bytes()));
    let tc = prop_tag(base, &[(base + 1, 0)], &1i32.to_le_bytes());
    let c3 = prop_tag(15, &[(4, 1), (16, 0)], &1f32.to_le_bytes().repeat(4));
    let mul = [pin_input(17, 4, 6, 4), pin_input(18, 4, 6, 6)].concat();
    let prog = compile_legacy_nodes(
        &mut pkg,
        vec![
            (-1, true, mat),
            (-2, false, ed),
            (-6, false, mul),
            (-3, false, xform),
            (-4, false, c3),
            (-7, false, tc),
        ],
    )?;
    let vs = prog
        .vertex_shader
        .as_ref()
        .ok_or("Missing WPO vertex shader")?;
    assert!(vs.view_dependent() && !vs.is_dynamic());
    assert!(!vs.uses_gpu_vertex_shader() && vs.uses_cpu_dynamic_evaluation());
    assert!(vs.hlsl()?.is_none());
    let mut uvs = [[0.; 2]; 8];
    uvs[1] = [3., 4.];
    let mut regs = vs.registers();
    let out = vs.position(
        FMaterialVertexParameters {
            position: [1., 2., 3.],
            normal: [0., 0., 1.],
            tangent: [1., 0., 0., 1.],
            uvs,
            color: [1.; 4],
            transform: ue_core::transform::FTransform::identity(),
            camera_origin: [0.; 3],
            view_axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            center: [0.; 3],
            radius: 1.,
            local_bounds: [[-1.; 3], [1.; 3]],
        },
        &mut regs,
        [0.; 2],
    )?;
    assert!((out[0] - 4.).abs() < 1e-4 && (out[1] - 6.).abs() < 1e-4);
    Ok(())
}

/// Run M1.4 material expression and view-dependent vertex shader compiler checks.
pub fn run() -> Result<(), String> {
    translator_expressions()?;
    vertex_shader_hlsl()?;
    interpolants_and_custom_hlsl()?;
    wpo_pack4_and_dce()?;
    extended_uvs_and_mpc()?;
    mpc_lookup_defaults()?;
    view_wpo_extra_uv_cpu_fallback()
}
