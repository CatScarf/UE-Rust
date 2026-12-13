use ue_engine::materials::{
    FMaterialOverride, FMaterialParameterInfo, FMaterialParameterValue as Value, UMaterialInstance,
};
use ue_engine::{material_input::FExpressionInput, static_material::FStaticMaterial};

/// Resolve scalar and vector overrides independently across a child-first chain.
pub fn parameters() {
    let parameter = |value| FMaterialOverride {
        info: FMaterialParameterInfo {
            name: "Tint".into(),
            association: "GlobalParameter".into(),
            index: -1,
        },
        value,
    };
    let child = UMaterialInstance {
        parent: Some("/Game/Parent".into()),
        parameters: vec![parameter(Value::Scalar(0.24))],
    };
    let parent = UMaterialInstance {
        parent: None,
        parameters: vec![
            parameter(Value::Scalar(0.5)),
            parameter(Value::Vector([0.4; 4])),
        ],
    };
    let mut chain = [child, parent];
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

/// Generate independent native tagged fields, follow a local graph link and reject a bad output.
pub fn graph() {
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
    ];
    let empty = Table {
        count: 0,
        offset: 0,
    };
    let mut package = FPackage {
        summary: FPackageFileSummary {
            ue4: 522,
            ue5: 1018,
            fortnite_main: None,
            name: "/Game/Test".into(),
            flags: 0,
            flags_offset: 0,
            header: 0,
            thumbnails: 0,
            asset_registry: 0,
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
    data.extend([0; 8]);
    let size = data.len() as u64;
    package.exports = vec![FObjectExport {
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
    data[1 + 8 + 36 + 5] = 2;
    assert!(UMaterialInstance::read(&data, &package).is_err());
}
