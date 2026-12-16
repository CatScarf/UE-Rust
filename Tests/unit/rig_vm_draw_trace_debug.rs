use rig_vm::rig_vm_draw_instruction::ERigVMDrawPrimitive;
use rig_vm::rig_vm_draw_interface::FRigVMDrawInterface;
use rig_vm::rig_vm_function_debug_line::FRigVMFunctionDebugLineNoSpace;
use rig_vm::rig_vm_function_debug_point::{ERigUnitDebugPointMode, FRigVMFunctionDebugPoint};
use rig_vm::rig_vm_function_debug_primitives::{
    FRigVMFunctionDebugArcNoSpace, FRigVMFunctionDebugBoxNoSpace,
};
use rig_vm::rig_vm_function_debug_transform::{
    ERigUnitDebugTransformMode, execute_debug_transform_array,
};
use rig_vm::rig_vm_function_visual_debug::{
    ERigUnitVisualDebugPointMode, execute_visual_debug_vector,
};
use rig_vm::rig_vm_function_visual_log::FRigVMVisualLogSink;
use rig_vm::rig_vm_trace::{FRigVMTrace, FRigVMTraceConstantData, FRigVMTraceExecuteData};
use rig_vm::rig_vm_trace_archive::{
    FRigVMTraceArchive, FRigVMTraceArchiveReader, FRigVMTraceArchiveWriter,
};
use ue_core::transform::FTransform;

/// Verify Batch 79 RigVM draw interface, trace archives, and debug draw functions.
pub fn run() -> Result<(), String> {
    let mut draw = FRigVMDrawInterface::default();
    let line = FRigVMFunctionDebugLineNoSpace {
        a: [0.0, 0.0, 0.0],
        b: [10.0, 0.0, 0.0],
        ..Default::default()
    };
    line.execute(&mut draw);
    assert_eq!(draw.container.len(), 1);
    assert_eq!(
        draw.container.instructions[0].primitive_type,
        ERigVMDrawPrimitive::Lines
    );

    let pt = FRigVMFunctionDebugPoint {
        vector: [1.0, 2.0, 3.0],
        mode: ERigUnitDebugPointMode::Point,
        ..Default::default()
    };
    pt.execute(&mut draw);

    let arc = FRigVMFunctionDebugArcNoSpace {
        detail: 8,
        ..Default::default()
    };
    arc.execute(&mut draw);
    assert_eq!(
        draw.container
            .instructions
            .last()
            .map(|i| i.positions.len()),
        Some(9)
    );

    let dbg_box = FRigVMFunctionDebugBoxNoSpace {
        box_min: [-5.0, -5.0, -5.0],
        box_max: [5.0, 5.0, 5.0],
        box_is_valid: true,
        ..Default::default()
    };
    dbg_box.execute(&mut draw);
    assert_eq!(
        draw.container
            .instructions
            .last()
            .map(|i| i.positions.len()),
        Some(24)
    );

    let transforms = [
        FTransform::identity(),
        FTransform {
            translation: [0.0, 0.0, 10.0],
            ..FTransform::identity()
        },
    ];
    execute_debug_transform_array(
        &mut draw,
        &transforms,
        &[-1, 0],
        ERigUnitDebugTransformMode::Point,
        rig_vm::FRigVMLinearColor::WHITE,
        1.0,
        2.0,
        FTransform::identity(),
        true,
    );
    execute_visual_debug_vector(
        &mut draw,
        [1.0, 0.0, 0.0],
        true,
        ERigUnitVisualDebugPointMode::Vector,
        rig_vm::FRigVMLinearColor::WHITE,
        1.0,
        5.0,
    );
    assert!(draw.container.instructions.iter().all(|i| i.is_valid()));

    let mut vlog = FRigVMVisualLogSink::default();
    vlog.log_text("LogRigVM", "Trace frame");
    vlog.log_sphere(
        "LogRigVM",
        "Goal",
        [1.0, 2.0, 3.0],
        4.0,
        rig_vm::FRigVMLinearColor::WHITE,
        true,
    );
    assert_eq!(vlog.entries.len(), 2);

    let mut archive = FRigVMTraceArchive::new();
    {
        let mut w = FRigVMTraceArchiveWriter::new(&mut archive);
        w.write_name("Forwards Solve");
        w.write_object_id(42);
        w.write_name("Forwards Solve");
    }
    {
        let mut r = FRigVMTraceArchiveReader::new(&archive);
        assert_eq!(r.read_name()?, "Forwards Solve");
        assert_eq!(r.read_object_id()?, 42);
        assert_eq!(r.read_name()?, "Forwards Solve");
    }

    let mut trace = FRigVMTrace::new();
    trace.recording_started();
    assert!(trace.trace_constant_data(FRigVMTraceConstantData {
        host_id: 99,
        vm_hash: 0x1234,
        ..Default::default()
    }));
    assert!(trace.trace_execute_data(FRigVMTraceExecuteData {
        host_id: 99,
        entries: "Forwards Solve".to_string(),
        ..Default::default()
    }));
    assert!(trace.constant_data(99).is_some());
    assert_eq!(trace.execute_samples().len(), 1);
    trace.recording_stopped();
    assert!(!trace.is_recording());
    Ok(())
}
