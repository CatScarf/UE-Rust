use rig_vm::rig_vm_asset_user_data::{UDataAssetLink, UNameSpacedUserData};
use rig_vm::rig_vm_blueprint_generated_class::URigVMBlueprintGeneratedClass;
use rig_vm::rig_vm_graph_function_definition::{
    FRigVMGraphFunctionHeader, FRigVMGraphFunctionIdentifier,
};
use rig_vm::rig_vm_graph_function_host::IRigVMGraphFunctionHost;
use rig_vm::rig_vm_nativized::{
    FRigVMNativizedEnumEnumerator, FRigVMNativizedStructField, URigVMNativized,
};
use rig_vm::rig_vm_node_layout::{FRigVMNodeLayout, FRigVMPinCategory};
use rig_vm::rig_vm_runtime_asset::{ERigVMAssetStatus, URigVMRuntimeAsset};
use rig_vm::rig_vm_user_workflow::{
    ERigVMUserWorkflowType, FRigVMUserWorkflow, URigVMUserWorkflowOptions,
};
use rig_vm::rig_vm_world_transform_data_source::URigVMWorldTransformDataSource;

/// Verify Batch 78 RigVM host, runtime asset, generated class, graph functions, and nativized VM.
pub fn run() -> Result<(), String> {
    let mut layout = FRigVMNodeLayout::default();
    let cat = FRigVMPinCategory {
        path: "Settings|Solver".to_string(),
        elements: vec!["Iterations".to_string(), "Tolerance".to_string()],
        expanded_by_default: true,
    };
    assert_eq!(cat.get_name(), "Solver");
    assert!(!cat.is_default_category());
    layout.categories.push(cat);
    assert!(layout.is_valid());
    assert_eq!(layout.find_category("Iterations"), Some("Settings|Solver"));

    let mut xform_src = URigVMWorldTransformDataSource::default();
    assert_eq!(URigVMWorldTransformDataSource::KEY, "OwnerWorldTransform");
    let moved = ue_core::transform::FTransform {
        translation: [10.0, 20.0, 30.0],
        ..ue_core::transform::FTransform::identity()
    };
    xform_src.set_world_transform(moved);
    assert_eq!(xform_src.world_transform().translation, [10.0, 20.0, 30.0]);

    let wf = FRigVMUserWorkflow::new(
        "Mirror Rig",
        "Mirror controls",
        ERigVMUserWorkflowType::NodeContext,
        "UMirrorOptions",
    );
    let mut opts = URigVMUserWorkflowOptions {
        class_name: "UMirrorOptions".to_string(),
        subject_path: "/Game/Rigs/CR_Hero".to_string(),
        workflow: wf.clone(),
        editable_property_count: 2,
        reports: Vec::new(),
    };
    assert!(wf.is_valid());
    assert!(wf.validate_options(&opts));
    assert!(opts.requires_dialog());
    opts.report_warning("No symmetric bone");
    assert_eq!(opts.reports.len(), 1);

    let mut user_data = UNameSpacedUserData::new("AnimMeta");
    user_data.set_user_data("Rig.Scale", "float", rig_vm::FRigVMValue::Float(1.25));
    assert!(user_data.contains_user_data("Rig.Scale"));
    let entry = user_data.get_user_data("Rig.Scale")?;
    assert_eq!(entry.get_name(), "Scale");
    let mut link = UDataAssetLink::new("AnimMeta", "");
    assert!(link.get_user_data("Rig.Scale").is_err());
    link.set_data_asset("/Game/Data/DA_Rig");
    link.base
        .set_user_data("Rig.Scale", "float", rig_vm::FRigVMValue::Float(2.0));
    assert!(link.get_user_data("Rig.Scale").is_ok());

    let mut asset = URigVMRuntimeAsset::new("CR_Hero");
    assert!(asset.is_up_to_date());
    asset.supported_event_names = vec!["Forwards Solve".to_string()];
    let var_desc = rig_vm::rig_vm_variable_description::FRigVMGraphVariableDescription {
        guid: rig_vm::FRigVMGuid::new_deterministic("AlphaVar"),
        name: "Alpha".to_string(),
        cpp_type: "float".to_string(),
        default_value: "0.75".to_string(),
        is_public: true,
        ..Default::default()
    };
    assert!(asset.add_member_variable(var_desc));
    assert_eq!(asset.status, ERigVMAssetStatus::Dirty);
    assert!(asset.set_variable_default_value("Alpha", "0.5"));
    assert!(asset.rename_member_variable("Alpha", "BlendAlpha"));

    let fn_id = FRigVMGraphFunctionIdentifier::new("Lib|ComputeFootIK", "/Game/Rigs/CR_Hero");
    let fn_header = FRigVMGraphFunctionHeader {
        library_pointer: fn_id.clone(),
        name: "ComputeFootIK".to_string(),
        ..Default::default()
    };
    asset
        .get_rig_vm_graph_function_store_mut()
        .add_function(fn_header, false);
    assert!(!asset.graph_function_store.is_function_public(&fn_id));
    assert!(
        asset
            .graph_function_store
            .mark_function_as_public(&fn_id, true)
    );
    assert!(asset.graph_function_store.is_function_public(&fn_id));
    asset.sync_public_graph_functions();
    assert_eq!(asset.public_graph_functions.len(), 1);

    let mut host = asset.instantiate_host(1);
    assert_eq!(host.get_override_root_path(), "Variables->");
    host.set_delta_time(1.0 / 30.0);
    assert!((host.current_frames_per_second() - 30.0).abs() < 1e-3);
    host.request_run_once_event("Forwards Solve");
    assert_eq!(host.evaluate_any_thread(), 1);
    assert_eq!(host.executed_events(), &["Forwards Solve".to_string()]);
    assert!(host.set_variable_from_string("BlendAlpha", "0.25"));
    assert_eq!(host.get_variable_as_string("BlendAlpha"), "0.250000");

    let mut bp_class = URigVMBlueprintGeneratedClass::new("CR_BP");
    bp_class.default_host.supported_events = vec!["Forwards Solve".to_string()];
    bp_class.update_supported_event_names();
    let bp_inst = bp_class.instantiate_object();
    assert_eq!(bp_inst.get_name(), "CR_BP");
    assert_eq!(bp_inst.get_override_root_path(), "");

    URigVMNativized::register_class_for_hash(0xCAFE_BABE, "URigVMNativized_Hero")?;
    assert_eq!(
        URigVMNativized::find_class_for_hash(0xCAFE_BABE)?,
        Some("URigVMNativized_Hero".to_string())
    );
    let mut nat = URigVMNativized::new(0xCAFE_BABE, "URigVMNativized_Hero");
    nat.set_localized_registry_from_string_deferred("REG_DATA");
    assert!(nat.initialize());
    assert_eq!(nat.applied_localized_registry(), Some("REG_DATA"));
    let field = FRigVMNativizedStructField {
        name: "X".to_string(),
        offset: 0,
        cpp_type: "float".to_string(),
    };
    assert!(URigVMNativized::validate_user_defined_struct_layout(
        4,
        4,
        std::slice::from_ref(&field),
        4,
        4,
        std::slice::from_ref(&field)
    ));
    let enumerator = FRigVMNativizedEnumEnumerator {
        name: "Idle".to_string(),
        value: 0,
    };
    assert!(URigVMNativized::validate_user_defined_enum_layout(
        1,
        std::slice::from_ref(&enumerator),
        1,
        std::slice::from_ref(&enumerator)
    ));
    Ok(())
}
