use ue_engine::materials::{
    FMaterialOverride, FMaterialParameterInfo, FMaterialParameterValue as Value, UMaterialInstance,
};
use ue_engine::{material_input::FExpressionInput, static_material::FStaticMaterial};

/// Keep hard edges, smoothing islands and vertex storage independent of material slots.
fn mesh_formats() {
    use static_mesh_description::FStaticMeshOperations;
    use ue_core::float16::FFloat16;
    let mut mesh = ue_engine::mesh::FMeshDescription {
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        triangles: vec![[0, 1, 2], [1, 0, 3]],
        ..Default::default()
    };
    assert!(
        FStaticMeshOperations::recompute_normals(&mut mesh, &Default::default(), false).is_ok()
    );
    assert_eq!(mesh.normals[0][0], mesh.normals[1][1]);
    assert!(FStaticMeshOperations::recompute_normals(&mut mesh, &[[0, 1]].into(), true).is_ok());
    assert_eq!(mesh.normals[0][0], [0., 0., -1.]);
    assert_eq!(mesh.normals[1][1], [0., -1., 0.]);
    let uv = 1. + 3. / 4096.;
    assert_eq!(FFloat16::encode(uv, false).value(), 1. + 1. / 1024.);
    assert_eq!(FFloat16::encode(uv, true).value(), 1.);
    assert_eq!(FFloat16::encode(1. + 1. / 2048., false).value(), 1.);
    let mut positions = [[-0.03125, 0.03125, 0.], [100., 0., 0.], [0., 100., 0.]];
    let leaf = [[0, 1, 2]];
    let Ok(grid) =
        nanite_builder::FPositionGrid::from_leaves(&positions, [leaf.as_slice()], i32::MIN)
    else {
        panic!("Failed to build an automatic position grid")
    };
    assert_eq!(grid.precision(), 4);
    grid.apply(&mut positions);
    assert_eq!(positions[0], [0., 0.0625, 0.]);
    let Ok(fit) = nanite_builder::FPositionGrid::from_leaves(&positions, [leaf.as_slice()], 43)
    else {
        panic!("Failed to fit a position stream")
    };
    assert_eq!(fit.precision(), 14);
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let Ok(identity) = render_core::FCompressedTransform::encode(basis) else {
        panic!("Failed to encode the identity basis")
    };
    assert_eq!(identity.0, [0x80008000, 0x4000, 0xc000c000, 0x0080c000]);
    assert_eq!(identity.decode(), basis);
    let reflected = [[0., -2., 0.], [-1., 0., 0.], [0., 0., -0.5]];
    let Ok(instance) = render_core::FCompressedTransform::encode(reflected) else {
        panic!("Failed to encode reflected axes")
    };
    assert_eq!(instance.decode(), reflected);
    let codec = nanite_builder::FNormalEncoding::new(-1);
    for normal in [
        [0., 0., 1.],
        [1., 0., 0.],
        [0., -1., 0.],
        [0., 0., -1.],
        [0.6, 0., -0.8],
    ] {
        let packed = codec.pack(normal);
        assert!(packed <= u16::MAX.into());
        let dot = codec
            .unpack(packed)
            .into_iter()
            .zip(normal)
            .map(|(x, y)| x * y)
            .sum::<f32>();
        assert!(dot > 0.9999);
    }
}

/// Resolve scalar and vector overrides independently across a child-first chain.
pub fn parameters() {
    use ue_engine::materials::FMaterialDefaultPaths as Defaults;
    let config = |text: &str| match ue_core::config::FConfigFile::parse(text.as_bytes()) {
        Ok(value) => value,
        Err(e) => panic!("Material defaults fixture: {e}"),
    };
    let legacy = config("[/Script/Engine.Engine]\nDefaultMaterialName=/Engine/Basic.Basic");
    let modern =
        config("[/Script/RenderAssets.MaterialInterface]\nDefaultMaterialName=/Game/Layer.Layer");
    let empty = config("[/Script/RenderAssets.MaterialInterface]\nDefaultMaterialName=");
    let custom =
        config("[/Script/RenderAssets.MaterialInterface]\nDefaultMaterialName=/Game/Override");
    assert_eq!(
        Defaults::surface(Some(&legacy), None),
        Some("/Engine/Basic")
    );
    assert_eq!(
        Defaults::surface(Some(&modern), Some(&legacy)),
        Some("/Game/Layer")
    );
    assert_eq!(Defaults::surface(Some(&legacy), Some(&empty)), None);
    assert_eq!(
        Defaults::surface(Some(&modern), Some(&custom)),
        Some("/Game/Override")
    );
    let mut mip = ue_engine::material_compiler::FMaterialProgram::default();
    let texels = [
        [0, 0, 255, 0],
        [255, 0, 0, 255],
        [255, 0, 0, 255],
        [0, 0, 255, 0],
    ];
    assert_eq!(mip.append_texture(2, 2, &texels, true), Ok(0));
    assert_eq!(mip.textures[0], [2., 2., 1., 1.]);
    assert_eq!(mip.textures[2], [1., 1., 1., 0.]);
    assert_eq!(mip.textures[3][0].to_le_bytes(), [188, 0, 188, 128]);
    let retained = mip.textures.clone();
    assert_eq!(mip.append_texture(1, 4, &texels, false), Ok(4));
    assert_eq!(retained.len(), 4);
    let mut data = render_core::FShaderParameters::default();
    data.append_vectors(&retained);
    assert_eq!(&data.bytes()[16..20], &texels[0]);
    assert_eq!(&data.bytes()[20..24], &texels[1]);
    assert_eq!(mip.textures[6], [1., 2., 0., 1.]);
    assert_eq!(mip.textures[9][0].to_le_bytes(), [128, 0, 128, 128]);
    assert!(mip.append_texture(2, 3, &texels, false).is_err());
    assert_eq!(mip.textures.len(), 10);
    assert_eq!(
        mip.append_texture_levels(2, 2, &texels, false, false),
        Ok(10)
    );
    assert_eq!(mip.textures.len(), 12);
    assert_eq!(mip.textures[10], [2., 2., 0., 0.]);
    assert!(
        mip.texture_resource(10)
            .is_ok_and(|page| page.mips.len() == 1 && page.mips[0].len() == 16)
    );
    mesh_formats();
    let parameter = |value| FMaterialOverride {
        info: FMaterialParameterInfo {
            name: "Tint".into(),
            association: "GlobalParameter".into(),
            index: -1,
        },
        value,
    };
    let child = UMaterialInstance {
        two_sided: Some(false),
        compatible_with_lumen_card_sharing: Some(false),
        parent: Some("/Game/Parent".into()),
        parameters: vec![parameter(Value::Scalar(0.24))],
    };
    let parent = UMaterialInstance {
        two_sided: Some(true),
        compatible_with_lumen_card_sharing: Some(true),
        parent: None,
        parameters: vec![
            parameter(Value::Scalar(0.5)),
            parameter(Value::Vector([0.4; 4])),
        ],
    };
    let mut chain = [child, parent];
    assert!(!UMaterialInstance::is_two_sided(&chain, true));
    chain[0].two_sided = None;
    assert!(UMaterialInstance::is_two_sided(&chain, false));
    assert!(UMaterialInstance::is_two_sided(&[], true));
    assert!(!UMaterialInstance::is_compatible_with_lumen_card_sharing(
        &chain, true
    ));
    assert!(UMaterialInstance::is_compatible_with_lumen_card_sharing(
        &chain[1..],
        false
    ));
    chain[0].parameters.push(parameter(Value::TextureExport {
        index: 7,
        object: "RenderTarget".to_owned(),
    }));
    chain[1]
        .parameters
        .push(parameter(Value::Texture(Some("/Game/Source".into()))));
    assert_eq!(UMaterialInstance::texture_parameter(&chain, "Tint"), None);
    assert_eq!(
        UMaterialInstance::texture_override(&chain, "Tint"),
        Some(&Value::TextureExport {
            index: 7,
            object: "RenderTarget".to_owned()
        })
    );
    assert_eq!(
        UMaterialInstance::resolve(&chain, "tint", false),
        Some(&Value::Scalar(0.24))
    );
    assert_eq!(
        UMaterialInstance::resolve(&chain, "TINT", true),
        Some(&Value::Vector([0.4; 4]))
    );
    assert_eq!(UMaterialInstance::resolve(&chain, "Tinted", false), None);
    chain[0].parameters[0].info.index = 0;
    assert_eq!(
        UMaterialInstance::resolve(&chain, "Tint", false),
        Some(&Value::Scalar(0.5))
    );
    let slot = |name: &str, source: &str| FStaticMaterial {
        name: name.into(),
        imported_name: source.into(),
        interface: Some(format!("/Game/{name}")),
    };
    let slots = [slot("A", "Original"), slot("B", "Secondary")];
    let overrides = [None, Some("/Game/C".into())];
    let groups = ["Original".into(), "Secondary".into()];
    let default = Some("/Engine/Default");
    assert_eq!(
        FStaticMaterial::shared_surface(&slots, &overrides, &groups, default),
        None
    );
    assert_eq!(
        FStaticMaterial::shared_surface(&slots, &[None, Some("/Game/A".into())], &groups, default),
        Some("/Game/A")
    );
    assert_eq!(
        FStaticMaterial::shared_surface(&[], &[], &groups, default),
        default
    );
    assert_eq!(
        FStaticMaterial::shared_surface(&[], &[], &[], default),
        default
    );
    assert_eq!(
        FStaticMaterial::resolve(&slots, &overrides, "original"),
        Some("/Game/A")
    );
    assert_eq!(
        FStaticMaterial::resolve(&slots, &overrides, "b"),
        Some("/Game/C")
    );
    assert_eq!(
        FStaticMaterial::resolve(&slots, &overrides, "Missing"),
        None
    );
    assert_eq!(FStaticMaterial::resolve(&[], &overrides, "Missing"), None);
}

/// Check direct links, inline colors and malformed material input records.
pub fn inputs() {
    let mut bytes = vec![0u8; 36];
    bytes[..4].copy_from_slice(&13i32.to_le_bytes());
    bytes.extend(1i32.to_le_bytes());
    let rgba = [0.3_f32, 0.6, 0.8, 1.];
    for c in rgba {
        bytes.extend(c.to_le_bytes());
    }
    let Ok(input) = FExpressionInput::read(&bytes, true) else {
        panic!("Valid color input rejected");
    };
    let mut pin = bytes[..36].to_vec();
    pin[4] = 2;
    pin[16] = 1;
    pin[24] = 1;
    let Ok(decoded) = FExpressionInput::link(&pin) else {
        panic!("Valid expression pin rejected");
    };
    assert_eq!(
        (decoded.expression, decoded.output, decoded.mask),
        (13, 2, [1, 0, 1, 0, 0])
    );
    assert!(decoded.constant.is_none());
    assert!(FExpressionInput::link(&pin[..35]).is_err());
    assert!(FExpressionInput::link(&bytes).is_err());
    assert_eq!(input.constant, Some(Value::Vector(rgba)));
    assert!(FExpressionInput::read(&bytes, false).is_err());
    for n in 0..bytes.len() {
        assert!(FExpressionInput::read(&bytes[..n], true).is_err());
    }
    bytes[36] = 0;
    bytes.truncate(44);
    let Ok(link) = FExpressionInput::read(&bytes, false) else {
        panic!("Valid link rejected");
    };
    assert_eq!(link.expression, 13);
    assert_eq!(link.constant, None);
    bytes[36] = 2;
    assert!(FExpressionInput::read(&bytes, false).is_err());
    bytes[36] = 1;
    bytes[40..].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(FExpressionInput::read(&bytes, false).is_err());
}

/// Emit one modern property with an explicit preorder type tree.
fn tag(name: u32, types: &[(u32, u32)], value: &[u8]) -> Vec<u8> {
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

/// Validate the live tint path independently of mounted editor content.
fn editor_emissive() {
    use ue_engine::material_compiler::{
        EMaterialParameterSource, FMaterialParameterBinding, FMaterialProgram,
    };
    let mut program = FMaterialProgram {
        instructions: vec![
            [2., 0., 0., 0.],
            [41., 0., 0., 0.],
            [28., 0., 1., 0.],
            [0., 0., 0., 0.],
            [6., 2., 3., 0.],
        ],
        parameters: vec![FMaterialParameterBinding {
            name: "Tint".into(),
            source: EMaterialParameterSource::Rgb,
            register: 3,
            default: [0.; 3],
        }],
        emissive_output: Some(4),
        ..Default::default()
    };
    assert!(program.editor_emissive("Other").is_err());
    let Ok(shader) = program.editor_emissive("Tint") else {
        panic!("Missing editor emissive program")
    };
    assert!(shader.contains("r3=Tint;") && shader.contains("r4=r2*r3;"));
    program.instructions[2][1] = 4.;
    assert!(program.editor_emissive("Tint").is_err());
}

/// Generate independent native tagged fields, follow a local graph link and reject a bad output.
pub fn graph() {
    editor_emissive();
    use core_uobject::resource::{FObjectExport, FObjectImport};
    use core_uobject::{
        package::{FPackage, FPackageFileSummary, Table},
        resource::FNameMap,
    };
    use ue_engine::material_input::FMaterialInputs;
    let names = [
        "None",
        "EditorOnlyData",
        "ObjectProperty",
        "BaseColor",
        "StructProperty",
        "ColorMaterialInput",
        "ParameterName",
        "NameProperty",
        "Paint",
        "ScalarParameterValues",
        "ArrayProperty",
        "ScalarParameterValue",
        "ParameterInfo",
        "MaterialParameterInfo",
        "Name",
        "ParameterValue",
        "FloatProperty",
        "StaticParametersRuntime",
        "StaticParameterSetRuntimeData",
        "StaticSwitchParameters",
        "StaticSwitchParameter",
        "BoolProperty",
        "bOverride",
        "Value",
        "A",
        "B",
        "ExpressionInput",
        "Input",
        "UTiling",
        "VTiling",
        "CoordinateIndex",
        "IntProperty",
        "R",
        "ConstAlpha",
        "Id",
        "Guid",
        "bUsePreviewValueAsDefault",
        "InputType",
        "ByteProperty",
        "EFunctionInputType",
        "FunctionInput_Scalar",
        "PreviewValue",
        "Vector4",
        "Roughness",
        "Metallic",
        "ScalarMaterialInput",
        "Specular",
        "Parent",
        "StaticComponentMaskParameters",
        "StaticComponentMaskParameter",
    ];
    let empty = Table {
        count: 0,
        offset: 0,
    };
    let mut package = FPackage {
        summary: FPackageFileSummary {
            ue4: 522,
            ue5: 1018,
            fortnite_main: Some(171),
            custom_versions: Vec::new(),
            name: "/Game/Test".into(),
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
        names: FNameMap(names.iter().map(|s| s.to_string()).collect()),
        imports: [
            "Material",
            "MaterialEditorOnlyData",
            "MaterialExpressionVectorParameter",
            "MaterialInstanceConstant",
            "MaterialExpressionStaticSwitchParameter",
            "MaterialExpressionReroute",
            "MaterialExpressionWorldPosition",
            "MaterialExpressionDivide",
            "MaterialExpressionLinearInterpolate",
        ]
        .iter()
        .map(|name| FObjectImport {
            class_package: "/Script/CoreUObject".into(),
            class_name: "Class".into(),
            name: name.to_string(),
            outer: 0,
            package: "/Script/Engine".into(),
            optional: false,
        })
        .collect(),
        exports: Vec::new(),
    };
    // A legacy material carries its input directly on the asset before native data.
    package.summary.ue5 = 1004;
    package.summary.fortnite_main = Some(170);
    let mut legacy = Vec::new();
    for field in [3u64, 4, 44, 5, 0, 0] {
        legacy.extend(field.to_le_bytes());
    }
    legacy.push(0);
    legacy.extend([0; 36]);
    legacy.extend(1u32.to_le_bytes());
    legacy.extend([51, 102, 204, 255]);
    legacy.extend([0; 8]);
    legacy.extend([1, 2, 3, 4]);
    package.exports.push(FObjectExport {
        super_index: 0,
        template_index: 0,
        class: -1,
        outer: 0,
        name: "Old".into(),
        offset: 0,
        size: legacy.len() as u64,
        asset: true,
        script: 0..0,
    });
    let Ok(old) = FMaterialInputs::evaluate(&legacy, &package, &[]) else {
        panic!("Legacy color input rejected")
    };
    assert_eq!(old.base_color, [0.8, 0.4, 0.2]);
    package.summary.fortnite_main = Some(171);
    assert!(FMaterialInputs::evaluate(&legacy, &package, &[]).is_err());
    let mut child = Vec::new();
    for field in [47u64, 2, 4] {
        child.extend(field.to_le_bytes());
    }
    child.push(0);
    child.extend((-1i32).to_le_bytes());
    child.extend([0; 8]);
    child.extend([1, 2, 3, 4]);
    package.exports[0].class = -4;
    package.exports[0].size = child.len() as u64;
    package.imports[0].package = "/Game/Parent".into();
    assert!(
        UMaterialInstance::read(&child, &package)
            .is_ok_and(|v| v.parent.as_deref() == Some("/Game/Parent"))
    );
    package.exports[0].size -= 5;
    assert!(UMaterialInstance::read(&child, &package).is_err());
    package.imports[0].package = "/Script/Engine".into();
    package.summary.ue5 = 1018;
    package.exports.clear();
    let mut link = vec![0; 56];
    link[..4].copy_from_slice(&3i32.to_le_bytes());
    let mut bytes = Vec::new();
    for (i, prop) in [
        tag(1, &[(2, 0)], &2i32.to_le_bytes()),
        tag(3, &[(4, 1), (5, 0)], &link),
        tag(6, &[(7, 0)], &8u64.to_le_bytes()),
    ]
    .into_iter()
    .enumerate()
    {
        let offset = bytes.len() as u64;
        bytes.push(0);
        bytes.extend(prop);
        bytes.extend([0; 8]);
        let size = bytes.len() as u64 - offset;
        package.exports.push(FObjectExport {
            super_index: 0,
            template_index: 0,
            class: -(i as i32) - 1,
            outer: 0,
            name: format!("Node{i}"),
            offset,
            size,
            asset: i == 0,
            script: 0..size,
        });
    }
    let instance = UMaterialInstance {
        two_sided: None,
        compatible_with_lumen_card_sharing: None,
        parent: None,
        parameters: vec![FMaterialOverride {
            info: FMaterialParameterInfo {
                name: "Paint".into(),
                association: "GlobalParameter".into(),
                index: -1,
            },
            value: Value::Vector([0.25, 0.5, 0.75, 1.]),
        }],
    };
    let Ok(surface) = FMaterialInputs::evaluate(&bytes, &package, &[instance]) else {
        panic!("Material graph rejected");
    };
    assert_eq!(surface.base_color, [0.25, 0.5, 0.75]);
    let output = package.exports[1].offset as usize + 1 + 8 + 24 + 5 + 4;
    bytes[output] = 1;
    assert!(FMaterialInputs::evaluate(&bytes, &package, &[]).is_err());
    let mut info = tag(14, &[(7, 0)], &8u64.to_le_bytes());
    info.extend([0; 8]);
    let mut array = 1i32.to_le_bytes().to_vec();
    array.extend(tag(12, &[(4, 1), (13, 0)], &info));
    array.extend(tag(15, &[(16, 0)], &0.875_f32.to_le_bytes()));
    array.extend([0; 8]);
    let mut data = vec![0];
    data.extend(tag(9, &[(10, 1), (4, 1), (11, 0)], &array));
    let mut switches = 2i32.to_le_bytes().to_vec();
    for enabled in [false, true] {
        switches.extend(tag(12, &[(4, 1), (13, 0)], &info));
        let mut flag = tag(if enabled { 22 } else { 23 }, &[(21, 0)], &[]);
        flag[24] = 16;
        switches.extend(flag);
        switches.extend([0; 8]);
    }
    let mut runtime = tag(19, &[(10, 1), (4, 1), (20, 0)], &switches);
    let mut mask = 1i32.to_le_bytes().to_vec();
    mask.extend(tag(12, &[(4, 1), (13, 0)], &info));
    for key in [22, 32, 25] {
        let mut flag = tag(key, &[(21, 0)], &[]);
        flag[24] = 16;
        mask.extend(flag);
    }
    mask.extend([0; 8]);
    runtime.extend(tag(48, &[(10, 1), (4, 1), (49, 0)], &mask));
    runtime.extend([0; 8]);
    data.extend(tag(17, &[(4, 1), (18, 0)], &runtime));
    data.extend([0; 8]);
    let size = data.len() as u64;
    let graph_exports = std::mem::take(&mut package.exports);
    package.exports = vec![FObjectExport {
        super_index: 0,
        template_index: 0,
        class: -4,
        outer: 0,
        name: "Instance".into(),
        offset: 0,
        size,
        asset: true,
        script: 0..size,
    }];
    let Ok(decoded) = UMaterialInstance::read(&data, &package) else {
        panic!("Instance rejected");
    };
    assert_eq!(decoded.parameters[0].info.name, "Paint");
    assert_eq!(decoded.parameters[0].value, Value::Scalar(0.875));
    assert_eq!(decoded.parameters.len(), 3);
    assert_eq!(
        UMaterialInstance::component_mask(std::slice::from_ref(&decoded), "paint"),
        Some([true, false, true, false])
    );
    assert_eq!(decoded.parameters[1].value, Value::StaticSwitch(false));
    let instance_exports = std::mem::replace(&mut package.exports, graph_exports);
    bytes[output] = 0;
    bytes[output - 4] = 4;
    let edge = |name, index: u8| {
        let mut input = [0; 36];
        input[0] = index;
        tag(name, &[(4, 1), (26, 0)], &input)
    };
    let mut switch = tag(6, &[(7, 0)], &8u64.to_le_bytes());
    switch.extend(edge(24, 4));
    switch.extend(edge(25, 5));
    for (class, props) in [(-5, switch), (-6, edge(27, 3))] {
        let offset = bytes.len() as u64;
        bytes.push(0);
        bytes.extend(props);
        bytes.extend([0; 8]);
        let size = bytes.len() as u64 - offset;
        package.exports.push(FObjectExport {
            super_index: 0,
            template_index: 0,
            class,
            outer: 0,
            name: format!("Route{class}"),
            offset,
            size,
            asset: false,
            script: 0..size,
        });
    }
    let mut active = decoded;
    assert!(FMaterialInputs::evaluate(&bytes, &package, std::slice::from_ref(&active)).is_ok());
    active.parameters[1].value = Value::StaticSwitch(true);
    assert!(
        FMaterialInputs::evaluate(&bytes, &package, &[active]).is_err_and(|e| e.contains("cycle"))
    );
    use ue_engine::material_compiler::FMaterialCompiler;
    let deny_import = |_: &str| Err("Unexpected package import".to_owned());
    assert!(
        FMaterialCompiler::compile(
            &bytes,
            &package,
            &[UMaterialInstance {
                two_sided: None,
                compatible_with_lumen_card_sharing: None,
                parent: None,
                parameters: vec![FMaterialOverride {
                    info: FMaterialParameterInfo {
                        name: "Paint".into(),
                        association: "GlobalParameter".into(),
                        index: -1
                    },
                    value: Value::StaticSwitch(true)
                }]
            }],
            &deny_import
        )
        .is_err_and(|e| e.contains("cycle"))
    );
    bytes[output - 4] = 8;
    for (class, props) in [
        (-7, Vec::new()),
        (-8, [edge(24, 6), edge(25, 0)].concat()),
        (-9, [edge(24, 7), edge(25, 7)].concat()),
    ] {
        let offset = bytes.len() as u64;
        bytes.push(0);
        bytes.extend(props);
        bytes.extend([0; 8]);
        let size = bytes.len() as u64 - offset;
        package.exports.push(FObjectExport {
            super_index: 0,
            template_index: 0,
            class,
            outer: 0,
            name: format!("Source{class}"),
            offset,
            size,
            asset: false,
            script: 0..size,
        });
    }
    let Ok(program) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("Varying graph rejected");
    };
    assert_eq!(
        program.instructions,
        [[1., 0., 0., 0.], [0., 2., 2., 2.], [7., 0., 1., 0.],]
    );
    assert_eq!(program.color, 2);
    use ue_engine::material_compiler::FMaterialShader;
    let Ok(shader) = FMaterialShader::translate(&program) else {
        panic!("Valid material rejected")
    };
    let code = shader.source();
    assert!(code.contains("MaterialExpression(7,Scene[base+3]"));
    assert!(code.contains("coords,r0,r1,zero)"));
    assert!(code.contains("return r2[0]"));
    let mut long = ue_engine::material_compiler::FMaterialProgram::default();
    long.instructions.push([1., 0., 0., 0.]);
    for i in 0..96 {
        long.instructions.push([8., i as f32, 0., 0.]);
    }
    long.color = 96;
    long.roughness_output = Some(0);
    let Ok(layout) = long.registers() else {
        panic!("Linear graph ran out of registers");
    };
    assert_eq!(layout.outputs(&long), 1 | (1 << 6));
    let op = layout.instruction(96, long.instructions[96]);
    assert_eq!(op, [520., 1., 0., 0.]);
    let mut variant = ue_engine::material_compiler::FMaterialProgram {
        instructions: program.instructions.clone(),
        color: 2,
        ..Default::default()
    };
    let roots = &mut package.exports[1];
    let original_graph = (roots.offset, roots.size, roots.script.clone());
    roots.offset = bytes.len() as u64;
    bytes.push(0);
    let mut base = [0; 56];
    base[36] = 1;
    base[40..44].copy_from_slice(&0.25f32.to_le_bytes());
    bytes.extend(tag(3, &[(4, 1), (5, 0)], &base));
    for (field, reference) in [(43, 6), (44, 7), (46, 6)] {
        let mut pin = [0; 44];
        pin[0] = reference;
        bytes.extend(tag(field, &[(4, 1), (45, 0)], &pin));
    }
    bytes.extend([0; 8]);
    roots.size = bytes.len() as u64 - roots.offset;
    roots.script = 0..roots.size;
    let Ok(multi) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("Multi-output material failed")
    };
    assert_eq!(multi.instructions[multi.color], [0., 0.25, 0., 0.]);
    assert_eq!(
        (multi.roughness_output, multi.metallic_output),
        (Some(1), Some(3))
    );
    assert_eq!(multi.output_indices(), Some((2 << 6) | (4 << 13)));
    let Ok(compiled) = FMaterialShader::translate(&multi) else {
        panic!("Multi-output translation failed")
    };
    assert!(compiled.source().contains("properties.x=saturate(r1"));
    assert!(compiled.source().contains("properties.y=saturate(r3"));
    assert!(compiled.source().contains("properties.z=saturate(r"));
    assert!(multi.specular_output.is_some());
    variant.roughness_output = Some(3);
    assert!(variant.output_indices().is_none());
    variant.roughness_output = None;
    let roots = &mut package.exports[1];
    (roots.offset, roots.size, roots.script) = original_graph;
    variant.instructions[1][1] = 4.;
    assert!(FMaterialShader::translate(&variant).is_ok_and(|s| s == shader));
    variant.instructions[2][1] = 1.;
    assert!(FMaterialShader::translate(&variant).is_ok_and(|s| s != shader));
    variant.instructions[2][1] = 2.;
    assert!(FMaterialShader::translate(&variant).is_err());
    variant.instructions[2] = [3., 0., 2., 1.];
    assert!(
        FMaterialShader::translate(&variant).is_ok_and(|s| s.source().contains("float4(0,0,2,1)"))
    );
    variant.instructions[2][2] = 3.;
    assert!(FMaterialShader::translate(&variant).is_err());
    variant.instructions[2][2] = 1.;
    variant.instructions[2][1] = 0.5;
    assert!(FMaterialShader::translate(&variant).is_err());
    assert!(program.textures.is_empty());
    package.imports[6].name = "MaterialExpressionPixelDepth".into();
    let Ok(depth) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("PixelDepth failed")
    };
    assert_eq!(depth.instructions[0], [13., 0., 0., 0.]);
    assert!(
        FMaterialShader::translate(&depth)
            .is_ok_and(|s| s.source().contains("MaterialExpression(13,"))
    );
    package.imports[6].name = "MaterialExpressionConstant".into();
    let source = &mut package.exports[5];
    source.offset = bytes.len() as u64;
    bytes.push(0);
    bytes.extend(tag(32, &[(16, 0)], &0.75f32.to_le_bytes()));
    bytes.extend([0; 8]);
    source.size = bytes.len() as u64 - source.offset;
    source.script = 0..source.size;
    let Ok(folded) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("Literal divide rejected");
    };
    assert_eq!(folded.instructions, [[0., 0.375, 0.375, 0.375]]);
    assert_eq!(folded.color, 0);
    package.imports[5].name = "MaterialExpressionOneMinus".into();
    bytes[output - 4] = 5;
    let inverse = &mut package.exports[4];
    inverse.offset = bytes.len() as u64;
    bytes.push(0);
    bytes.extend(edge(27, 6));
    bytes.extend([0; 8]);
    inverse.size = bytes.len() as u64 - inverse.offset;
    inverse.script = 0..inverse.size;
    let Ok(complement) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("OneMinus failed")
    };
    assert_eq!(complement.instructions, [[0., 0.25, 0.25, 0.25]]);
    bytes[output - 4] = 8;
    let lerp = &mut package.exports[7];
    lerp.offset = bytes.len() as u64;
    bytes.push(0);
    bytes.extend(edge(24, 7));
    bytes.extend(edge(25, 6));
    bytes.extend(tag(33, &[(16, 0)], &1f32.to_le_bytes()));
    bytes.extend([0; 8]);
    lerp.size = bytes.len() as u64 - lerp.offset;
    lerp.script = 0..lerp.size;
    package.imports[6].name = "MaterialExpressionTextureCoordinate".into();
    let source = &mut package.exports[5];
    source.offset = bytes.len() as u64;
    bytes.push(0);
    bytes.extend(tag(28, &[(16, 0)], &2f32.to_le_bytes()));
    bytes.extend(tag(29, &[(16, 0)], &3f32.to_le_bytes()));
    bytes.extend([0; 8]);
    source.size = bytes.len() as u64 - source.offset;
    source.script = 0..source.size;
    let Ok(uv) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("Texture coordinate graph rejected");
    };
    assert_eq!(uv.instructions, [[12., 2., 3., 0.]]);
    assert_eq!(uv.color, 0);
    let source = &mut package.exports[5];
    let end = bytes.len();
    bytes.truncate(end - 8);
    bytes.extend(tag(30, &[(31, 0)], &1i32.to_le_bytes()));
    bytes.extend([0; 8]);
    source.size = bytes.len() as u64 - source.offset;
    source.script = 0..source.size;
    let Ok(secondary) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("Secondary UV graph rejected")
    };
    assert_eq!(secondary.instructions, [[12., 2., 3., 1.]]);
    bytes.truncate(end - 8);
    bytes.extend(tag(30, &[(31, 0)], &8i32.to_le_bytes()));
    bytes.extend([0; 8]);
    assert!(
        FMaterialCompiler::compile(&bytes, &package, &[], &deny_import)
            .is_err_and(|e| e.contains("Invalid UV index 8"))
    );
    bytes.truncate(end);
    bytes[end - 8..].fill(0);
    package.exports[5].size = end as u64 - package.exports[5].offset;
    package.exports[5].script = 0..package.exports[5].size;
    package.imports[6].name = "MaterialExpressionFunctionInput".into();
    bytes[output - 4] = 6;
    let source = &mut package.exports[5];
    source.offset = bytes.len() as u64;
    bytes.push(0);
    bytes.extend(tag(34, &[(4, 1), (35, 0)], &[7; 16]));
    let mut use_preview = tag(36, &[(21, 0)], &[]);
    use_preview[24] = 16;
    bytes.extend(use_preview);
    bytes.extend(tag(37, &[(38, 1), (39, 0)], &40u64.to_le_bytes()));
    let vector: Vec<_> = [0.375f64, 2., 3., 4.]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect();
    bytes.extend(tag(41, &[(4, 1), (42, 0)], &vector));
    bytes.extend([0; 8]);
    source.size = bytes.len() as u64 - source.offset;
    source.script = 0..source.size;
    let Ok(preview) = FMaterialCompiler::compile(&bytes, &package, &[], &deny_import) else {
        panic!("Default function value failed")
    };
    assert_eq!(preview.instructions, [[0., 0.375, 0.375, 0.375]]);
    let value = bytes.len() - 40;
    bytes[value..value + 8].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(
        FMaterialCompiler::compile(&bytes, &package, &[], &deny_import)
            .is_err_and(|e| e.contains("Non-finite"))
    );
    bytes[output - 4] = 99;
    assert!(FMaterialCompiler::compile(&bytes, &package, &[], &deny_import).is_err());
    package.exports = instance_exports;
    data[1 + 8 + 36 + 5] = 2;
    assert!(UMaterialInstance::read(&data, &package).is_err());
}
