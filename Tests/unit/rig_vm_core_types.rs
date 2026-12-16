use rig_vm::{
    ERigVMLogSeverity, ERigVMSaveOnCompile, EScriptErrorDispatch, FRigVMArchiveTraceBracket,
    FRigVMArchiveTraceRegistry,
};

/// Verify Batch 74 RigVM core foundation modules against UE 6 semantics.
pub fn run() -> Result<(), String> {
    let mut module = rig_vm::FRigVMModule::new();
    assert!(!module.is_started());
    module.startup_module();
    assert!(module.is_started());
    assert!(module.is_trace_extension_registered());
    assert!(module.is_property_layout_registered());
    module.shutdown_module();
    assert!(!module.is_started());

    let prev_obj = rig_vm::rig_vm_module::set_uobject_support(false);
    assert!(!rig_vm::rig_vm_module::supports_uobjects());
    rig_vm::rig_vm_module::set_uobject_support(prev_obj);
    assert!(rig_vm::rig_vm_module::supports_uobjects());

    assert_eq!(
        FRigVMArchiveTraceBracket::archive_offset_to_string(1_234_567),
        "[  1.234.567]"
    );
    let mut trace_reg = FRigVMArchiveTraceRegistry::new();
    let mut bracket =
        FRigVMArchiveTraceBracket::begin(&mut trace_reg, 7, "TestArchive", 1024, "Root", true);
    bracket.add_entry(2048, "ByteCode");
    let lines = bracket
        .end(&mut trace_reg)
        .map_err(|e| format!("Archive trace end: {e}"))?;
    assert_eq!(lines.len(), 2);
    assert_eq!(trace_reg.active_count(), 0);

    let wildcard = rig_vm::FRigVMUnknownType::new();
    assert_eq!(wildcard.hash(), 0);
    assert_eq!(
        rig_vm::FRigVMUnknownType::static_struct_name(),
        "FRigVMUnknownType"
    );

    let guid = rig_vm::FRigVMVariant::generate_guid("/Game/Rigs/CR_Hero");
    assert!(guid.is_valid());
    let tag = rig_vm::FRigVMTag::new(
        "Deprecated",
        "",
        "Old variant",
        rig_vm::FRigVMLinearColor::WHITE,
        true,
        true,
    );
    assert!(tag.is_valid());
    assert_eq!(tag.get_label(), "Deprecated");
    let variant = rig_vm::FRigVMVariant {
        guid,
        tags: vec![tag.clone()],
    };
    let vref = rig_vm::FRigVMVariantRef::new("/Game/Rigs/CR_Hero", variant);
    assert!(vref.is_valid());
    assert_ne!(vref.type_hash(), 0);
    assert!(!rig_vm::FRigVMGuid::default().is_valid());

    let mut log = rig_vm::FRigVMLog::new();
    let once_warn = rig_vm::FRigVMLogSettings::new(ERigVMLogSeverity::Warning, true);
    let repeat_info = rig_vm::FRigVMLogSettings::new(ERigVMLogSeverity::Info, false);
    log.report(once_warn, "FnA", 3, "Duplicate warning");
    log.report(once_warn, "FnA", 3, "Duplicate warning");
    log.report(repeat_info, "FnB", 3, "Loop 0");
    log.report(repeat_info, "FnB", 3, "Loop 1");
    log.report(
        rig_vm::FRigVMLogSettings::new(ERigVMLogSeverity::Error, true),
        "FnC",
        3,
        "Fatal error",
    );
    assert_eq!(log.entries.len(), 4);
    assert_eq!(log.get_entries(ERigVMLogSeverity::Warning, true).len(), 2);
    log.remove_redundant_entries();
    assert_eq!(log.entries.len(), 4);
    for entry in &mut log.entries {
        entry.reported = true;
    }
    log.remove_redundant_entries();
    assert_eq!(log.entries.len(), 3);
    log.clear_reported_flags();
    assert!(log.entries.iter().all(|e| !e.reported));

    let mut sink = rig_vm::FScriptErrorSink::new();
    let cat = rig_vm::FScriptErrorLogCategory::new("LogRigVM");
    sink.raise_script_error_or_log("No frame", &cat);
    sink.active_script_frame = true;
    sink.raise_script_error_or_log("With frame", &cat);
    sink.raise_script_warning_or_log("Warn frame", &cat);
    assert_eq!(sink.records[0].dispatch, EScriptErrorDispatch::LogError);
    assert_eq!(sink.records[1].dispatch, EScriptErrorDispatch::ScriptError);
    assert_eq!(
        sink.records[2].dispatch,
        EScriptErrorDispatch::ScriptWarning
    );

    let mut visit = rig_vm::FRigVMInstructionVisitInfo::new();
    visit.setup_instruction_tracking(4, 2);
    visit.set_instruction_visited_during_last_run(1);
    visit.set_instruction_visited_during_last_run(1);
    visit.add_instruction_index_to_visit_order(1);
    visit.set_callable_visited_during_last_run(0);
    assert_eq!(visit.get_instruction_visited_count_during_last_run(1), 2);
    assert_eq!(visit.get_callable_visited_count_during_last_run(0), 1);
    visit.set_first_entry_event_in_event_queue("Forwards Solve");
    {
        let guard = rig_vm::FFirstEntryEventGuard::new(&mut visit, "Backwards Solve");
        assert_eq!(
            guard.visit_info().first_entry_event_in_event_queue(),
            "Backwards Solve"
        );
    }
    assert_eq!(visit.first_entry_event_in_event_queue(), "Forwards Solve");

    let mut prof = rig_vm::FRigVMProfilingInfo::new();
    prof.setup_instruction_tracking(3, 1, true);
    assert_eq!(prof.get_instruction_cycles_during_last_run(0), u64::MAX);
    prof.set_instruction_cycles_during_last_run(0, 500);
    prof.add_instruction_cycles_during_last_run(0, 250);
    assert_eq!(prof.get_instruction_cycles_during_last_run(0), 750);
    prof.start_profiling(true);
    prof.set_overall_cycles(4_000);
    prof.stop_profiling();
    assert!((prof.last_execution_micro_seconds() - 4.0).abs() < 1e-6);

    let editor_settings = rig_vm::URigVMEditorSettings::default();
    assert_eq!(editor_settings.save_on_compile, ERigVMSaveOnCompile::Never);
    assert!(editor_settings.enable_context_menu_time_slicing);
    assert!((editor_settings.minimum_fuzzy_score - 25.0).abs() < 1e-6);
    let project_settings = rig_vm::URigVMProjectSettings {
        variant_tags: vec![tag],
    };
    assert!(project_settings.find_tag("Deprecated").is_some());
    assert!(!project_settings.get_tag("Missing").is_valid());
    Ok(())
}
