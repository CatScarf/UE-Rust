use rig_vm::rig_vm_debug_info::{ERigVMStepMode, FRigVMDebugInfo};
use rig_vm::rig_vm_memory_common::{
    FRigVMCommonOperand, FRigVMInstructionSetExecuteState, FRigVMMemoryStorageImportErrorContext,
};
use rig_vm::rig_vm_memory_deprecated::FRigVMMemoryContainer;
use rig_vm::rig_vm_memory_storage::{
    ERigVMExecuteResult, FRigVMLazyBranch, FRigVMStorageBranchInfo, FRigVMStorageMemoryHandle,
    URigVMMemoryStorage,
};
use rig_vm::rig_vm_object_archive::{
    FRigVMObjectArchive, FRigVMObjectArchiveReader, FRigVMObjectArchiveWriter,
};

/// Verify Batch 77 RigVM memory common, storage, deprecated, property bag, archive, and debug info.
pub fn run() -> Result<(), String> {
    let mut exec_state = FRigVMInstructionSetExecuteState::new();
    assert!(exec_state.requires_execute(10, 100));
    assert!(!exec_state.requires_execute(10, 100));
    assert!(exec_state.requires_execute(10, 101));

    let op = FRigVMCommonOperand::new(rig_vm::ERigVMMemoryType::Debug, 4, 2);
    assert!(op.is_valid());
    assert_eq!(op.container_index(), 2);
    assert_eq!(op.format_operand(), "Debug(4,2)");
    let mut err_ctx = FRigVMMemoryStorageImportErrorContext::default();
    err_ctx.record_error("bad value");
    assert_eq!(err_ctx.num_errors, 1);

    let mut storage = URigVMMemoryStorage::new(rig_vm::ERigVMMemoryType::Work);
    let desc = rig_vm::rig_vm_variable_description::FRigVMPropertyDescription {
        name: "Speed".to_string(),
        cpp_type: "float".to_string(),
        default_value: "12.5".to_string(),
        ..Default::default()
    };
    storage.property_bag.add_properties(&[desc]);
    assert_eq!(storage.num(), 1);
    assert_eq!(
        storage.get_value(0),
        Some(&rig_vm::FRigVMValue::Float(12.5))
    );
    assert!(storage.set_data_from_string(0, "25.0"));
    assert_eq!(
        storage.get_value(0),
        Some(&rig_vm::FRigVMValue::Float(25.0))
    );
    let handle = FRigVMStorageMemoryHandle::new(0, None);
    assert_eq!(
        handle.get_input_data(&storage, None),
        Some(&rig_vm::FRigVMValue::Float(25.0))
    );

    let mut lazy = FRigVMLazyBranch::new(1, "EvalBranch");
    assert_eq!(
        FRigVMStorageBranchInfo::get_fixed_array_label("Items", "_0"),
        "Items_0"
    );
    let mut calls = 0;
    let res1 = lazy.execute_if_required(&mut exec_state, 7, 55, || {
        calls += 1;
        ERigVMExecuteResult::Succeeded
    });
    let res2 = lazy.execute_if_required(&mut exec_state, 7, 55, || {
        calls += 1;
        ERigVMExecuteResult::Succeeded
    });
    assert_eq!(res1, ERigVMExecuteResult::Succeeded);
    assert_eq!(res2, ERigVMExecuteResult::Succeeded);
    assert_eq!(calls, 1);

    let mut legacy = FRigVMMemoryContainer::new(rig_vm::ERigVMMemoryType::Work);
    let r_idx = legacy.add_plain_register("Bias", "float", 4, 2, 16);
    if let Some(bytes) = legacy.register_bytes_mut(r_idx, 0) {
        bytes[0..4].copy_from_slice(&3.25f32.to_le_bytes());
    }
    let read_back = legacy
        .register_bytes(r_idx, 0)
        .ok_or("Missing legacy register bytes")?;
    let mut f_bytes = [0u8; 4];
    f_bytes.copy_from_slice(&read_back[0..4]);
    assert!((f32::from_le_bytes(f_bytes) - 3.25).abs() < 1e-6);

    let mut archive = FRigVMObjectArchive::default();
    archive
        .versions
        .insert(rig_vm::FRigVMGuid::new(1, 2, 3, 4), 18);
    {
        let mut writer = FRigVMObjectArchiveWriter::new(&mut archive);
        writer.write_name("Spine_01");
        writer.write_name("Pelvis");
        writer.write_name("Spine_01");
    }
    let encoded = archive.to_archive_string();
    let mut decoded_archive = FRigVMObjectArchive::default();
    assert!(decoded_archive.set_from_string(&encoded));
    let mut reader = FRigVMObjectArchiveReader::new(&decoded_archive);
    assert_eq!(reader.read_name()?, "Spine_01");
    assert_eq!(reader.read_name()?, "Pelvis");
    assert_eq!(reader.read_name()?, "Spine_01");

    let mut dbg = FRigVMDebugInfo::new();
    dbg.run_to_instruction(5);
    assert!(dbg.should_stop(&[0], &[0], 5));
    assert_eq!(dbg.step_condition().mode, ERigVMStepMode::Stopped);
    dbg.step_into();
    dbg.begin_execution();
    assert!(!dbg.should_stop(&[0], &[0], 5));
    assert!(dbg.should_stop(&[0, 5], &[0], 0));
    dbg.step_out();
    dbg.begin_execution();
    assert!(!dbg.should_stop(&[0, 5], &[0], 0));
    assert!(dbg.should_stop(&[0], &[0], 6));
    Ok(())
}
