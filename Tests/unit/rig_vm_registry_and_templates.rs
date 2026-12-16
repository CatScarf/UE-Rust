use rig_vm::rig_vm_function::{
    ERigVMFunctionArgumentDirection, ERigVMPinDirection, FRigVMFunctionArgument,
};
use rig_vm::rig_vm_registry::{FRigVMRegistry, FRigVMRegistryNoLock};
use rig_vm::rig_vm_registry_handle::FRigVMRegistryHandleLock;
use rig_vm::rig_vm_struct as vm_struct;
use rig_vm::rig_vm_template::{FRigVMTemplate, FRigVMTemplateArgumentInfo, FRigVMTemplateTypeMap};
use std::collections::HashSet;

/// Verify Batch 76 RigVM function, struct, template, registry, and registry-handle modules.
pub fn run() -> Result<(), String> {
    assert_eq!(vm_struct::get_next_aggregate_name("A"), "B");
    assert_eq!(vm_struct::get_next_aggregate_name("9"), "10");
    assert_eq!(vm_struct::get_next_aggregate_name("Item_2"), "Item_3");
    assert_eq!(vm_struct::get_next_aggregate_name("Pin"), "Pin_1");
    assert!((vm_struct::get_ratio_from_index(2, 5) - 0.5).abs() < 1e-6);
    assert!(vm_struct::validate_control_flow_blocks(&["ExecuteContext", "Completed"]).is_ok());
    assert!(vm_struct::validate_control_flow_blocks(&["Completed", "Loop"]).is_err());

    let valid_ext = HashSet::from([
        vm_struct::FRigVMStructMeta::INPUT,
        vm_struct::FRigVMStructMeta::EXTERNAL_VARIABLE,
    ]);
    assert_eq!(
        vm_struct::get_pin_direction_from_property_meta(&valid_ext),
        ERigVMPinDirection::Input
    );
    let bad_ext = HashSet::from([
        vm_struct::FRigVMStructMeta::INPUT,
        vm_struct::FRigVMStructMeta::OUTPUT,
        vm_struct::FRigVMStructMeta::EXTERNAL_VARIABLE,
    ]);
    assert_eq!(
        vm_struct::get_pin_direction_from_property_meta(&bad_ext),
        ERigVMPinDirection::Hidden
    );

    let mut upgrade = vm_struct::FRigVMStructUpgradeInfo {
        old_struct: "FRigUnit_OldAdd".to_string(),
        new_struct: "FRigUnit_NewAdd".to_string(),
        ..Default::default()
    };
    upgrade.add_remapped_pin("A", "Left", true, false);
    upgrade.add_remapped_pin("A.X", "LeftAxis.X", true, false);
    assert!(upgrade.is_valid());
    assert_eq!(upgrade.remap_pin("Node1.A.Y", true, true), "Node1.Left.Y");
    assert_eq!(
        upgrade.remap_pin("Node1.A.X", true, true),
        "Node1.LeftAxis.X"
    );
    assert_eq!(upgrade.add_aggregate_pin(""), "C");

    let mut reg = FRigVMRegistryNoLock::new_global();
    let handle = FRigVMRegistryHandleLock::new(&reg, true);
    assert!(handle.is_valid());
    assert!(handle.is_lock_enabled());
    assert!(reg.num_types() >= 30);

    let ti = *reg.type_index();
    assert!(reg.is_execute_type(ti.execute));
    assert!(reg.is_array_type(ti.float_array));
    assert_eq!(reg.get_array_dimensions_for_type(ti.float_array), 1);
    assert_eq!(
        reg.get_array_type_from_base_type_index(ti.float_type),
        ti.float_array
    );
    assert_eq!(
        reg.get_base_type_from_array_type_index(ti.float_array),
        ti.float_type
    );
    assert!(reg.can_match_types(ti.float_type, ti.double_type, true));
    assert!(!reg.can_match_types(ti.float_type, ti.double_type, false));

    let f_idx = reg.register_function(
        "FRigUnit_MathFloatAdd::Execute",
        "FRigUnit_MathFloatAdd",
        vec![
            FRigVMFunctionArgument::new("A", "float", ERigVMFunctionArgumentDirection::Input),
            FRigVMFunctionArgument::new("B", "float", ERigVMFunctionArgumentDirection::Input),
            FRigVMFunctionArgument::new("Result", "float", ERigVMFunctionArgumentDirection::Output),
        ],
    );
    let func = reg
        .find_function("FRigUnit_MathFloatAdd::Execute")
        .ok_or("Missing registered function")?;
    assert_eq!(func.get_method_name(), "Execute");
    assert_eq!(func.get_argument_index("Result"), Some(2));
    let key = FRigVMRegistryNoLock::get_nativized_callable_key("MyLib::Add", 0x1234_5678);
    assert!(reg.register_nativized_callable(key, f_idx));
    assert!(reg.find_function_by_callable_hash(key).is_some());

    let infos = vec![
        FRigVMTemplateArgumentInfo::from_types(
            "A",
            ERigVMPinDirection::Input,
            vec![ti.float_type, ti.double_type, ti.int32_type],
        ),
        FRigVMTemplateArgumentInfo::from_types(
            "B",
            ERigVMPinDirection::Input,
            vec![ti.float_type, ti.double_type, ti.int32_type],
        ),
        FRigVMTemplateArgumentInfo::from_types(
            "Result",
            ERigVMPinDirection::Output,
            vec![ti.float_type, ti.double_type, ti.int32_type],
        ),
    ];
    let _tpl_idx = reg.get_or_add_template_from_arguments("Add", &infos, false);
    let tpl = reg
        .find_template("Add(in A,in B,out Result)")
        .ok_or("Missing Add template")?;
    let mut query = FRigVMTemplateTypeMap::from([("A".to_string(), ti.double_type)]);
    let perm = tpl
        .fully_resolve(&mut query, &reg)
        .ok_or("Failed to resolve double permutation")?;
    assert_eq!(perm, 1);
    assert_eq!(query.get("Result").copied(), Some(ti.double_type));

    let roundtrip_str = FRigVMTemplate::get_string_from_argument_types(&query, &reg);
    let parsed = tpl.get_argument_types_from_string(&roundtrip_str, &reg);
    assert_eq!(parsed, query);

    let locked = FRigVMRegistry::new_global();
    let count = locked.read(FRigVMRegistryNoLock::num_types)?;
    assert!(count >= 30);
    Ok(())
}
