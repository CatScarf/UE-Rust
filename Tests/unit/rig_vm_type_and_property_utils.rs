use rig_vm::rig_vm_name_cache::{ERigVMSearchCase, FRigVMNameCache};
use rig_vm::rig_vm_property_path::FRigVMPropertyPath;
use rig_vm::rig_vm_property_utils as prop_utils;
use rig_vm::rig_vm_string_utils as str_utils;
use rig_vm::rig_vm_type_utils as type_utils;
use std::collections::BTreeMap;

/// Verify Batch 75 RigVM string, type, property, name-cache, path, and variable modules.
pub fn run() -> Result<(), String> {
    assert_eq!(
        str_utils::make_template_notation("Add", &["float", "float", "float"]),
        "Add(float,float,float)"
    );
    assert_eq!(
        str_utils::split_node_path_at_start("CollapseA|CollapseB|CollapseC"),
        Some(("CollapseA", "CollapseB|CollapseC"))
    );
    assert_eq!(
        str_utils::split_node_path_at_end("CollapseA|CollapseB|CollapseC"),
        Some(("CollapseA|CollapseB", "CollapseC"))
    );
    assert_eq!(
        str_utils::split_pin_path_at_end("Node.Color.R"),
        Some(("Node.Color", "R"))
    );

    let split_dv =
        str_utils::split_default_value("(X=1.0, Y=(A=2, B=\"hello, \\\"world\\\"\"), Z=3)");
    assert_eq!(split_dv.len(), 3);
    assert_eq!(split_dv[0], "X=1.0");
    assert_eq!(split_dv[1], "Y=(A=2,B=\"hello, \\\"world\\\"\")");
    assert_eq!(split_dv[2], "Z=3");

    let original = "Line1\nTab\t\"Quote\"\\End";
    let quoted = str_utils::quote_default_value(original);
    assert_eq!(str_utils::unquote_default_value(&quoted), original);

    let mut bad = "9Bad-Name.Test 123".to_string();
    str_utils::sanitize_name(&mut bad, false, false, 12, true);
    assert_eq!(bad, "_Bad-Name_Te");

    assert_eq!(
        str_utils::make_snake_name("EulerTransform", true),
        "euler_transform"
    );
    assert_eq!(
        str_utils::make_snake_name("Euler Transform", true),
        "euler_transform"
    );

    assert!(type_utils::is_array_type("TArray<FVector>"));
    assert_eq!(
        type_utils::base_type_from_array_type("TArray<FVector>"),
        "FVector"
    );
    assert!(type_utils::requires_cpp_type_object("TArray<FVector>"));
    assert!(!type_utils::requires_cpp_type_object("TArray<FString>"));
    assert!(!type_utils::requires_cpp_type_object("uint32"));
    assert!(!type_utils::can_text_import_resolve_reference(
        "TArray<float>",
        None
    ));
    assert!(type_utils::can_text_import_resolve_reference(
        "TObjectPtr<UObject>",
        None
    ));
    assert!(type_utils::is_inert_native_text_importer(
        "/Script/CoreUObject",
        "Guid"
    ));
    assert!(!type_utils::is_inert_native_text_importer(
        "/Script/CoreUObject",
        "SoftObjectPath"
    ));

    let mut prefix_cache = type_utils::FRigVMPluginsPrefixCache::new();
    prefix_cache.mount_plugin("ControlRig", &["ControlRig", "ControlRigEditor"]);
    assert_eq!(
        prefix_cache.get_plugin_name("/Script/ControlRig.RigUnit_PBIK"),
        "ControlRig"
    );
    assert_eq!(
        prefix_cache.get_plugin_name("/ControlRig/Rigs/CR_Mannequin.CR_Mannequin"),
        "ControlRig"
    );

    let vec_struct =
        type_utils::FRigVMTypeObject::script_struct("/Script/CoreUObject", "Vector", "FVector");
    let (arr_name, arr_obj) =
        prop_utils::get_type_from_property(&prop_utils::ERigVMPropertyKind::Array(Box::new(
            prop_utils::ERigVMPropertyKind::Struct(vec_struct.clone()),
        )));
    assert_eq!(arr_name, "TArray<FVector>");
    assert_eq!(arr_obj, Some(vec_struct.clone()));
    assert!(prop_utils::are_properties_compatible(
        &prop_utils::ERigVMPropertyKind::Float,
        &prop_utils::ERigVMPropertyKind::Double,
    ));
    let sample_val = rig_vm::FRigVMValue::Array(vec![
        rig_vm::FRigVMValue::Float(1.5),
        rig_vm::FRigVMValue::Float(2.5),
    ]);
    assert_ne!(prop_utils::get_property_hash_stable(&sample_val), 0);
    assert_ne!(prop_utils::get_property_hash_fast(&sample_val), 0);

    let mut name_cache = FRigVMNameCache::default();
    assert_eq!(name_cache.concat("Spine_", "01"), "Spine_01");
    assert_eq!(name_cache.left("Spine_01", 5), "Spine");
    assert_eq!(name_cache.right("Spine_01", 2), "01");
    assert_eq!(name_cache.left_chop("Spine_01", 3), "Spine");
    assert_eq!(name_cache.right_chop("Spine_01", 6), "01");
    assert_eq!(
        name_cache.replace("Left_Arm", "left", "Right", ERigVMSearchCase::IgnoreCase),
        "Right_Arm"
    );
    assert!(name_cache.starts_with("Spine_01", "spine", ERigVMSearchCase::IgnoreCase));
    assert!(name_cache.ends_with("Spine_01", "01", ERigVMSearchCase::CaseSensitive));
    assert!(name_cache.contains("Spine_01", "INE_", ERigVMSearchCase::IgnoreCase));

    let path = FRigVMPropertyPath::parse("TArray<FTransform>", "[1].Translation.X");
    assert_eq!(path.as_str(), "[1].Translation.X");
    assert_eq!(
        path.get_name(),
        "PropertyPath_TArray_FTransform__1_Translation_X"
    );
    let mut root = rig_vm::FRigVMValue::Array(vec![
        rig_vm::FRigVMValue::Struct(BTreeMap::new()),
        rig_vm::FRigVMValue::Struct(BTreeMap::from([(
            "Translation".to_string(),
            rig_vm::FRigVMValue::Struct(BTreeMap::from([(
                "X".to_string(),
                rig_vm::FRigVMValue::Double(42.0),
            )])),
        )])),
    ]);
    assert_eq!(
        path.resolve_value(&root),
        Some(&rig_vm::FRigVMValue::Double(42.0))
    );
    if let Some(slot) = path.resolve_value_mut(&mut root) {
        *slot = rig_vm::FRigVMValue::Double(99.5);
    }
    assert_eq!(
        path.resolve_value(&root),
        Some(&rig_vm::FRigVMValue::Double(99.5))
    );

    let guid = rig_vm::FRigVMGuid::new_deterministic("MyVar");
    let mut var_desc = rig_vm::rig_vm_variable_description::FRigVMGraphVariableDescription {
        guid,
        name: "TargetPos".to_string(),
        is_public: true,
        expose_to_cinematics: true,
        ..Default::default()
    };
    var_desc.change_type("FVector", Some(vec_struct));
    let ext = var_desc.to_external_variable();
    assert!(ext.is_valid(true));
    assert_eq!(ext.def.get_extended_cpp_type(), "FVector");
    let prop_desc =
        rig_vm::rig_vm_variable_description::property_description_from_variable_description(
            &var_desc, false,
        );
    assert!(prop_desc.is_valid());
    assert_eq!(
        prop_desc.property_flags & rig_vm::rig_vm_variable_description::CPF_INTERP,
        rig_vm::rig_vm_variable_description::CPF_INTERP
    );
    Ok(())
}
