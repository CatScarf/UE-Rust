use rig_vm::FRigVMValue;
use rig_vm::rig_vm_dispatch_array::{
    DEFAULT_RIG_VM_MAX_ARRAY_SIZE, ERigVMArrayOpKind, FRigVMArrayIteratorState,
    FRigVMDispatchArrayBase,
};
use rig_vm::rig_vm_dispatch_array::{
    FRigVMDispatchArrayAdd, FRigVMDispatchArrayDifference, FRigVMDispatchArrayInsert,
    FRigVMDispatchArrayIntersection, FRigVMDispatchArrayUnion,
};
use rig_vm::rig_vm_dispatch_array::{
    FRigVMDispatchArrayFind, FRigVMDispatchArrayGetAtIndex, FRigVMDispatchArrayIterator,
    FRigVMDispatchArrayReverse,
};
use rig_vm::rig_vm_dispatch_cast_enum::{FRigVMDispatchCastEnumToInt, FRigVMDispatchCastIntToEnum};
use rig_vm::rig_vm_dispatch_cast_object::{FRigVMDispatchCastObject, FRigVMObjectCastValue};
use rig_vm::rig_vm_dispatch_constant::FRigVMDispatchConstant;
use rig_vm::rig_vm_dispatch_core::{FRigVMDispatchCoreEquals, FRigVMDispatchCoreNotEquals};
use rig_vm::rig_vm_dispatch_if::FRigVMDispatchIf;
use rig_vm::rig_vm_dispatch_make_struct::{FRigVMDispatchBreakStruct, FRigVMDispatchMakeStruct};
use rig_vm::rig_vm_dispatch_print::{FRigVMDispatchPrint, FRigVMPrintScreenMessage};
use rig_vm::rig_vm_dispatch_select::FRigVMDispatchSelectInt32;
use rig_vm::rig_vm_dispatch_switch::{
    FRigVMDispatchSwitchEnum, FRigVMDispatchSwitchInt32, FRigVMSwitchEnumEntry,
};
use rig_vm::rig_vm_function_console_variable::{
    FRigVMConsoleVariableStore, FRigVMConsoleVariableValue, FRigVMFunctionGetConsoleVariableBool,
    FRigVMFunctionGetConsoleVariableFloat, FRigVMFunctionGetConsoleVariableInt,
};
use rig_vm::rig_vm_function_control_flow::{
    FRigVMFunctionControlFlowBranch, FRigVMFunctionControlFlowRunOnce,
    FRigVMFunctionControlFlowTimer,
};
use rig_vm::rig_vm_function_name as name_fn;
use rig_vm::rig_vm_function_string as str_fn;
use rig_vm::rig_vm_log::FRigVMLog;
use rig_vm::rig_vm_name_cache::FRigVMNameCache;
use rig_vm::rig_vm_registry::FRigVMRegistryNoLock;
use rig_vm::rig_vm_variant::FRigVMLinearColor;

/// Verify RigVM dispatches, array ops, control flow, CVars, string and UE 6 name tests.
pub fn run() -> Result<(), String> {
    test_core_constant_if_select_switch()?;
    test_array_dispatches()?;
    test_cast_struct_print_and_control_flow()?;
    test_console_variables_strings_and_names()?;
    Ok(())
}

/// Verify CoreEquals, Constant, If lazy branching, SelectInt32 fallback, and Switch dispatches.
fn test_core_constant_if_select_switch() -> Result<(), String> {
    let registry = FRigVMRegistryNoLock::new_global();
    let eq = FRigVMDispatchCoreEquals::equals();
    if !eq.execute(&FRigVMValue::Int(7), &FRigVMValue::Int(7)) {
        return Err("CoreEquals failed on equal ints".into());
    }
    if !FRigVMDispatchCoreNotEquals::execute(&FRigVMValue::Int(7), &FRigVMValue::Int(8)) {
        return Err("CoreNotEquals failed on distinct ints".into());
    }
    let int_idx = registry.get_type_index_from_cpp_type("int32");
    let const_types = FRigVMDispatchConstant::on_new_argument_type(int_idx);
    if FRigVMDispatchConstant::get_node_title(&const_types, &registry) != "Constant int32" {
        return Err("Constant title mismatch".into());
    }

    let mut false_evaluated = false;
    let picked = FRigVMDispatchIf::execute_lazy(
        true,
        || FRigVMValue::Int(42),
        || {
            false_evaluated = true;
            FRigVMValue::Int(99)
        },
    );
    if false_evaluated || picked != FRigVMValue::Int(42) {
        return Err("If dispatch did not lazily short-circuit".into());
    }

    let mut log = FRigVMLog::default();
    let cases = [FRigVMValue::Int(10), FRigVMValue::Int(20)];
    let fallback = FRigVMDispatchSelectInt32::execute(5, &cases, Some(&mut log));
    if fallback != Some(FRigVMValue::Int(10)) || log.entries.len() != 1 {
        return Err("SelectInt32 out-of-range fallback mismatch".into());
    }

    let blocks = FRigVMDispatchSwitchInt32::get_control_flow_blocks("(Cases=((),(),()))");
    if blocks != vec!["Cases.0", "Cases.1", "Cases.2", "Completed"] {
        return Err(format!("SwitchInt32 blocks mismatch: {blocks:?}"));
    }
    let mut block = String::new();
    FRigVMDispatchSwitchInt32::execute(2, &mut block);
    if block != "Cases.2" {
        return Err("SwitchInt32 first step mismatch".into());
    }
    FRigVMDispatchSwitchInt32::execute(2, &mut block);
    if block != "Completed" {
        return Err("SwitchInt32 completion mismatch".into());
    }

    let entries = [
        FRigVMSwitchEnumEntry {
            value: 10,
            display_name: "Alpha".into(),
            hidden: false,
        },
        FRigVMSwitchEnumEntry {
            value: 20,
            display_name: "HiddenBeta".into(),
            hidden: true,
        },
        FRigVMSwitchEnumEntry {
            value: 30,
            display_name: "Gamma".into(),
            hidden: false,
        },
    ];
    let enum_blocks = FRigVMDispatchSwitchEnum::get_control_flow_blocks(&entries);
    if enum_blocks != vec!["Cases.0", "Cases.2", "Completed"] {
        return Err(format!("SwitchEnum blocks mismatch: {enum_blocks:?}"));
    }
    let mut eblock = String::new();
    FRigVMDispatchSwitchEnum::execute(30, &entries, &mut eblock);
    if eblock != "Cases.2" {
        return Err("SwitchEnum lookup mismatch".into());
    }
    Ok(())
}

/// Verify all array dispatch mutations, set operations, negative wrapping, and iterator ratios.
fn test_array_dispatches() -> Result<(), String> {
    if FRigVMDispatchArrayBase::get_factory_name_for_op_code(ERigVMArrayOpKind::ArrayUnion)
        != "DISPATCH_RigVMDispatch_ArrayUnion"
    {
        return Err("Array factory name mismatch".into());
    }
    let mut arr = vec![FRigVMValue::Int(1), FRigVMValue::Int(2)];
    let added = FRigVMDispatchArrayAdd::execute(
        &mut arr,
        FRigVMValue::Int(3),
        DEFAULT_RIG_VM_MAX_ARRAY_SIZE,
    );
    if added != 2 || FRigVMDispatchArrayGetAtIndex::execute(&arr, -1) != Some(FRigVMValue::Int(3)) {
        return Err("ArrayAdd or negative GetAtIndex mismatch".into());
    }
    FRigVMDispatchArrayInsert::execute(
        &mut arr,
        -1,
        FRigVMValue::Int(99),
        DEFAULT_RIG_VM_MAX_ARRAY_SIZE,
    );
    if arr
        != vec![
            FRigVMValue::Int(1),
            FRigVMValue::Int(2),
            FRigVMValue::Int(99),
            FRigVMValue::Int(3),
        ]
    {
        return Err("ArrayInsert negative wrap mismatch".into());
    }
    FRigVMDispatchArrayReverse::execute(&mut arr);
    let (found_idx, found) = FRigVMDispatchArrayFind::execute(&arr, &FRigVMValue::Int(99));
    if !found || found_idx != 1 {
        return Err("ArrayReverse + ArrayFind mismatch".into());
    }

    let mut set_a = vec![
        FRigVMValue::Int(1),
        FRigVMValue::Int(2),
        FRigVMValue::Int(2),
    ];
    let set_b = vec![FRigVMValue::Int(2), FRigVMValue::Int(3)];
    let diff = FRigVMDispatchArrayDifference::execute(&set_a, &set_b);
    let inter = FRigVMDispatchArrayIntersection::execute(&set_a, &set_b);
    if diff != vec![FRigVMValue::Int(1), FRigVMValue::Int(3)] || inter != vec![FRigVMValue::Int(2)]
    {
        return Err("ArrayDifference or ArrayIntersection mismatch".into());
    }
    FRigVMDispatchArrayUnion::execute(&mut set_a, &set_b, DEFAULT_RIG_VM_MAX_ARRAY_SIZE);
    if set_a
        != vec![
            FRigVMValue::Int(1),
            FRigVMValue::Int(2),
            FRigVMValue::Int(3),
        ]
    {
        return Err("ArrayUnion deduplication mismatch".into());
    }

    let mut iter_state = FRigVMArrayIteratorState::default();
    let mut ratios = Vec::new();
    loop {
        FRigVMDispatchArrayIterator::execute(&set_a, &mut iter_state, None);
        if iter_state.block_to_run == "Completed" {
            break;
        }
        ratios.push(iter_state.ratio);
    }
    if ratios.len() != 3 || (ratios[1] - 0.5).abs() > 1e-6 || (ratios[2] - 1.0).abs() > 1e-6 {
        return Err(format!("ArrayIterator ratios mismatch: {ratios:?}"));
    }
    Ok(())
}

/// Verify CastEnum, CastObject, Make/BreakStruct, Print, and Branch/RunOnce/Timer control flow.
fn test_cast_struct_print_and_control_flow() -> Result<(), String> {
    let mut log = FRigVMLog::default();
    if FRigVMDispatchCastEnumToInt::execute(3, Some(&mut log)) != 3 || !log.entries.is_empty() {
        return Err("CastEnumToInt valid cast failed".into());
    }
    let _ = FRigVMDispatchCastIntToEnum::execute(-1, Some(&mut log));
    if log.entries.len() != 1 {
        return Err("CastIntToEnum invalid -1 did not log error".into());
    }

    let actor_cls = FRigVMObjectCastValue {
        object_id: 7,
        class_hierarchy: vec!["Class".into(), "Object".into()],
        represented_class_hierarchy: Some(vec!["Character".into(), "Pawn".into(), "Actor".into()]),
    };
    if FRigVMDispatchCastObject::execute(Some(&actor_cls), "Class", Some("Actor")).is_none() {
        return Err("CastObject valid TSubclassOf<Actor> failed".into());
    }
    if FRigVMDispatchCastObject::execute(Some(&actor_cls), "Class", Some("Component")).is_some() {
        return Err("CastObject should reject incompatible MetaClass".into());
    }

    let v = FRigVMValue::Int(12);
    if FRigVMDispatchBreakStruct::execute(&FRigVMDispatchMakeStruct::execute(&v)) != v {
        return Err("MakeStruct/BreakStruct round-trip failed".into());
    }

    let mut screen: Vec<FRigVMPrintScreenMessage> = Vec::new();
    FRigVMDispatchPrint::execute(
        "TestVM",
        7,
        "Val=",
        &FRigVMValue::Int(55),
        true,
        2.0,
        FRigVMLinearColor::WHITE,
        Some(&mut log),
        Some(&mut screen),
    );
    if screen.len() != 1 || screen[0].text != "[0007] Val=55" {
        return Err("DispatchPrint screen format mismatch".into());
    }

    let mut branch = FRigVMFunctionControlFlowBranch {
        condition: true,
        block_to_run: String::new(),
    };
    branch.execute();
    if branch.block_to_run != "True" {
        return Err("ControlFlowBranch True step failed".into());
    }
    branch.execute();
    if branch.block_to_run != "Completed" {
        return Err("ControlFlowBranch Completed step failed".into());
    }

    let mut once = FRigVMFunctionControlFlowRunOnce::default();
    once.execute();
    if once.block_to_run != "Once" {
        return Err("ControlFlowRunOnce first run failed".into());
    }
    once.block_to_run.clear();
    once.execute();
    if once.block_to_run != "Completed" {
        return Err("ControlFlowRunOnce second run should skip Once".into());
    }

    let mut timer = FRigVMFunctionControlFlowTimer {
        duration: 1.0,
        speed: 1.0,
        ..FRigVMFunctionControlFlowTimer::default()
    };
    timer.execute(0.5);
    if timer.block_to_run != "JustStarted" || (timer.ratio - 0.5).abs() > 1e-5 {
        return Err("ControlFlowTimer JustStarted mismatch".into());
    }
    timer.execute(0.0);
    if timer.block_to_run != "IsRunning" {
        return Err("ControlFlowTimer IsRunning mismatch".into());
    }
    timer.block_to_run.clear();
    timer.execute(0.6);
    if timer.block_to_run != "JustFinished" || (timer.ratio - 1.0).abs() > 1e-5 {
        return Err("ControlFlowTimer JustFinished mismatch".into());
    }
    Ok(())
}

/// Verify ConsoleVariable caching, String ops, FromString security guard, and UE 6 Name tests.
fn test_console_variables_strings_and_names() -> Result<(), String> {
    let mut store = FRigVMConsoleVariableStore::default();
    store.set("r.RigVM.Enable", FRigVMConsoleVariableValue::Bool(true));
    store.set("r.RigVM.Count", FRigVMConsoleVariableValue::Int(16));
    store.set("r.RigVM.Scale", FRigVMConsoleVariableValue::Float(2.5));
    let mut cb = FRigVMFunctionGetConsoleVariableBool {
        name: "r.RigVM.Enable".into(),
        ..FRigVMFunctionGetConsoleVariableBool::default()
    };
    cb.execute(&store, None);
    let mut ci = FRigVMFunctionGetConsoleVariableInt {
        name: "r.RigVM.Count".into(),
        ..FRigVMFunctionGetConsoleVariableInt::default()
    };
    ci.execute(&store, None);
    let mut cf = FRigVMFunctionGetConsoleVariableFloat {
        name: "r.RigVM.Scale".into(),
        ..FRigVMFunctionGetConsoleVariableFloat::default()
    };
    cf.execute(&store, None);
    if !cb.value || ci.value != 16 || (cf.value - 2.5).abs() > 1e-6 {
        return Err("ConsoleVariable readback mismatch".into());
    }

    let mut pad = str_fn::FRigVMFunctionStringPadInteger {
        value: 4,
        digits: 3,
        result: String::new(),
    };
    pad.execute();
    if pad.result != "004" {
        return Err(format!("StringPadInteger mismatch: {}", pad.result));
    }

    let mut to_int = str_fn::FRigVMFunctionStringToInteger {
        value: "Joint_042".into(),
        chop_left: true,
        chop_right: false,
        result: -1,
        success: false,
    };
    to_int.execute(None);
    if !to_int.success || to_int.result != 42 {
        return Err("StringToInteger ChopLeft mismatch".into());
    }
    if str_fn::FRigDispatchFromString::execute("/Game/Obj", "TObjectPtr<UObject>", None).is_ok() {
        return Err("FromString must reject reference-resolving object types".into());
    }

    // Ported UE 6 RigVMFunction_Name.cpp automation tests.
    let mut cache = FRigVMNameCache::default();
    let mut concat = name_fn::FRigVMFunctionNameConcat {
        a: "Control".into(),
        b: "Rig".into(),
        result: String::new(),
    };
    concat.execute(&mut cache);
    if concat.result != "ControlRig" {
        return Err("NameConcat Control+Rig failed".into());
    }
    let mut trunc = name_fn::FRigVMFunctionNameTruncate {
        name: "ControlRig".into(),
        count: 3,
        from_end: true,
        ..name_fn::FRigVMFunctionNameTruncate::default()
    };
    trunc.execute(&mut cache);
    if trunc.chopped != "Rig" || trunc.remainder != "Control" {
        return Err("NameTruncate FromEnd failed".into());
    }
    let mut rep = name_fn::FRigVMFunctionNameReplace {
        name: "ControlRig".into(),
        old: "Control".into(),
        new_name: "Foo".into(),
        result: String::new(),
    };
    rep.execute(&mut cache);
    if rep.result != "FooRig" {
        return Err("NameReplace failed".into());
    }
    let mut suffix = name_fn::FRigVMFunctionGetNameNumericSuffix {
        name: "Bone_12".into(),
        ..name_fn::FRigVMFunctionGetNameNumericSuffix::default()
    };
    suffix.execute();
    if !suffix.success || suffix.suffix != 12 {
        return Err("GetNameNumericSuffix failed".into());
    }
    Ok(())
}
