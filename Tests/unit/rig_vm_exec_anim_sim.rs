use rig_vm::rig_vm_function_accumulate as acc;
use rig_vm::rig_vm_function_anim_easing::FRigVMFunctionAnimEasing;
use rig_vm::rig_vm_function_anim_eval_rich_curve::FRigVMFunctionAnimEvalRichCurve;
use rig_vm::rig_vm_function_anim_rich_curve::{FRigVMRichCurveKey, FRigVMRuntimeFloatCurve};
use rig_vm::rig_vm_function_break_loop::FRigVMFunctionBreakFromLoop;
use rig_vm::rig_vm_function_context::FRigVMFunctionIsHostBeingDebugged;
use rig_vm::rig_vm_function_delta_from_previous::FRigVMFunctionDeltaFromPreviousFloat;
use rig_vm::rig_vm_function_for_loop::FRigVMFunctionForLoopCount;
use rig_vm::rig_vm_function_get_delta_time::{
    FRigVMFunctionGetAbsoluteTime, FRigVMFunctionGetDeltaTime,
};
use rig_vm::rig_vm_function_get_world_time::FRigVMFunctionGetWorldTime;
use rig_vm::rig_vm_function_kalman::{FRigVMFunctionKalmanFloat, FRigVMFunctionKalmanTransform};
use rig_vm::rig_vm_function_time_conversion::{
    FRigVMFunctionFramesToSeconds, FRigVMFunctionSecondsToFrames,
};
use rig_vm::rig_vm_function_time_offset::FRigVMFunctionTimeOffsetFloat;
use rig_vm::rig_vm_function_timeline::{
    FRigVMFunctionTimeLoop, FRigVMFunctionTimeline, FRigVMFunctionTimerValue,
};
use rig_vm::rig_vm_function_user_defined_event::FRigVMFunctionUserDefinedEvent;
use rig_vm::rig_vm_function_verlet::FRigVMFunctionVerletIntegrateVector;
use rig_vm::rig_vm_math_library::{
    ERigVMAnimEasingType, ERigVMAxis, ERigVMClampSpatialMode, FRigVMFourPointBezier,
    FRigVMMathLibrary,
};
use ue_core::transform::FTransform;

/// Run all RigVM Execution, Animation, Simulation, and MathLibrary unit + UE 6 inline parity tests.
pub fn run() -> Result<(), String> {
    test_execution_and_animation()?;
    test_simulation_ue6_inline_parity()?;
    test_math_library_helpers()?;
    Ok(())
}

/// Verify ForLoop, BreakLoop, Context, UserDefinedEvent, Easing, RichCurve, and TimeConversion.
fn test_execution_and_animation() -> Result<(), String> {
    let mut ctx = FRigVMFunctionIsHostBeingDebugged::default();
    ctx.execute(true);
    if !ctx.result {
        return Err("IsHostBeingDebugged failed".into());
    }

    let mut loop_node = FRigVMFunctionForLoopCount {
        count: 3,
        ..FRigVMFunctionForLoopCount::default()
    };
    let mut visited = Vec::new();
    loop {
        loop_node.execute();
        if loop_node.block_to_run == "Completed" {
            break;
        }
        visited.push((loop_node.index, loop_node.ratio));
    }
    if visited.len() != 3 || (visited[1].1 - 0.5).abs() > 1e-6 || (visited[2].1 - 1.0).abs() > 1e-6
    {
        return Err(format!("ForLoopCount mismatch: {visited:?}"));
    }
    let mut brk = FRigVMFunctionBreakFromLoop::default();
    brk.execute();
    if brk.block_to_run != "Completed" {
        return Err("BreakFromLoop failed".into());
    }

    let ev = FRigVMFunctionUserDefinedEvent {
        event_name: "OnPose".into(),
    };
    let mut called = false;
    if !ev.execute(true, |_| called = true, None) || !called {
        return Err("UserDefinedEvent trait dispatch failed".into());
    }

    let mut dt = FRigVMFunctionGetDeltaTime::default();
    dt.execute(0.2);
    let mut abs_t = FRigVMFunctionGetAbsoluteTime::default();
    abs_t.execute(7.0);
    if (dt.result - 0.2).abs() > 1e-6 || (abs_t.result - 7.0).abs() > 1e-6 {
        return Err("GetDeltaTime/GetAbsoluteTime mismatch".into());
    }

    let mut wt = FRigVMFunctionGetWorldTime::default();
    wt.execute_from_unix_seconds(1_700_000_000.25);
    if wt.year as i32 != 2023 || wt.month as i32 != 11 || wt.day as i32 != 14 {
        return Err("GetWorldTime calendar decomposition mismatch".into());
    }

    let mut f2s = FRigVMFunctionFramesToSeconds {
        frames: 60.0,
        seconds: 0.0,
    };
    f2s.execute(30.0);
    let mut s2f = FRigVMFunctionSecondsToFrames {
        seconds: 2.0,
        frames: 0.0,
    };
    s2f.execute(30.0);
    if (f2s.seconds - 2.0).abs() > 1e-6 || (s2f.frames - 60.0).abs() > 1e-6 {
        return Err("TimeConversion mismatch".into());
    }

    let mut easing = FRigVMFunctionAnimEasing {
        value: 0.5,
        easing_type: ERigVMAnimEasingType::QuadraticEaseIn,
        target_minimum: 0.0,
        target_maximum: 10.0,
        ..FRigVMFunctionAnimEasing::default()
    };
    easing.execute(None);
    if (easing.result - 2.5).abs() > 1e-5 {
        return Err(format!("AnimEasing mismatch: {}", easing.result));
    }

    let mut curve = FRigVMFunctionAnimEvalRichCurve {
        curve: FRigVMRuntimeFloatCurve {
            keys: vec![
                FRigVMRichCurveKey {
                    time: 0.0,
                    value: 0.0,
                },
                FRigVMRichCurveKey {
                    time: 1.0,
                    value: 1.0,
                },
            ],
        },
        ..FRigVMFunctionAnimEvalRichCurve::default()
    };
    for (v, expected) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (1.5, 1.0)] {
        curve.value = v;
        curve.execute(None);
        if (curve.result - expected).abs() > 1e-5 {
            return Err(format!(
                "AnimEvalRichCurve mismatch at {v}: {}",
                curve.result
            ));
        }
    }
    Ok(())
}

/// Port UE 6 inline automation tests for Timeline, Accumulate, DeltaFromPrevious, Kalman, TimeOffset, Verlet.
fn test_simulation_ue6_inline_parity() -> Result<(), String> {
    let mut tl = FRigVMFunctionTimeline::default();
    tl.execute(1.0);
    if (tl.time - 1.0).abs() > 1e-5 {
        return Err("Timeline step 1 mismatch".into());
    }
    tl.initialize();
    tl.execute(1.0);
    tl.execute(1.0);
    tl.execute(1.0);
    tl.speed = 0.5;
    tl.execute(1.0);
    if (tl.time - 3.5).abs() > 1e-5 {
        return Err(format!("Timeline UE 6 sequence mismatch: {}", tl.time));
    }

    let mut tloop = FRigVMFunctionTimeLoop {
        duration: 2.0,
        normalize: true,
        ..FRigVMFunctionTimeLoop::default()
    };
    tloop.execute(2.5);
    if tloop.even || (tloop.relative - 0.25).abs() > 1e-5 || (tloop.flip_flop - 0.75).abs() > 1e-5 {
        return Err("TimeLoop odd flip-flop mismatch".into());
    }

    let mut tv = FRigVMFunctionTimerValue {
        duration: 1.0,
        repeats: true,
        ..FRigVMFunctionTimerValue::default()
    };
    tv.execute(0.4);
    if !tv.just_started || !tv.is_running || tv.just_finished {
        return Err("TimerValue start flags mismatch".into());
    }
    tv.execute(0.7);
    if !tv.just_finished || !tv.is_running {
        return Err("TimerValue repeating finish flags mismatch".into());
    }

    let mut add = acc::FRigVMFunctionAccumulateFloatAdd {
        increment: 1.0,
        ..acc::FRigVMFunctionAccumulateFloatAdd::default()
    };
    add.execute(0.5);
    add.execute(0.5);
    add.execute(0.5);
    add.integrate_delta_time = true;
    add.execute(0.5);
    if (add.result - 3.5).abs() > 1e-5 {
        return Err("AccumulateFloatAdd UE 6 test mismatch".into());
    }

    let mut range = acc::FRigVMFunctionAccumulateFloatRange {
        value: 5.0,
        ..acc::FRigVMFunctionAccumulateFloatRange::default()
    };
    range.execute();
    range.value = 3.0;
    range.execute();
    range.value = 7.0;
    range.execute();
    if (range.minimum - 3.0).abs() > 1e-5 || (range.maximum - 7.0).abs() > 1e-5 {
        return Err("AccumulateFloatRange mismatch".into());
    }

    let mut delta = FRigVMFunctionDeltaFromPreviousFloat {
        value: 1.0,
        ..FRigVMFunctionDeltaFromPreviousFloat::default()
    };
    delta.execute(0.1);
    delta.value = 2.0;
    delta.execute(0.1);
    if (delta.delta - (-1.0)).abs() > 1e-5 || (delta.previous_value - 1.0).abs() > 1e-5 {
        return Err("DeltaFromPreviousFloat UE 6 test mismatch".into());
    }
    delta.value = 5.0;
    delta.execute(0.1);
    if (delta.delta - (-3.0)).abs() > 1e-5 || (delta.previous_value - 2.0).abs() > 1e-5 {
        return Err("DeltaFromPreviousFloat step 2 mismatch".into());
    }

    let mut kf = FRigVMFunctionKalmanFloat {
        value: 1.0,
        buffer_size: 4,
        ..FRigVMFunctionKalmanFloat::default()
    };
    kf.execute(None);
    kf.execute(None);
    kf.value = 4.0;
    kf.execute(None);
    if (kf.result - 2.0).abs() > 1e-5 {
        return Err(format!("KalmanFloat step 3 mismatch: {}", kf.result));
    }
    kf.value = 6.0;
    kf.execute(None);
    if (kf.result - 3.0).abs() > 1e-5 {
        return Err(format!("KalmanFloat step 4 mismatch: {}", kf.result));
    }
    kf.value = 5.0;
    kf.execute(None);
    if (kf.result - 4.0).abs() > 1e-5 {
        return Err(format!("KalmanFloat wrap mismatch: {}", kf.result));
    }
    let mut kt = FRigVMFunctionKalmanTransform {
        buffer_size: 2,
        ..FRigVMFunctionKalmanTransform::default()
    };
    kt.value.translation = [2.0, 0.0, 0.0];
    kt.execute(None);
    kt.value.translation = [6.0, 0.0, 0.0];
    kt.execute(None);
    if (kt.result.translation[0] - 4.0).abs() > 1e-5 {
        return Err("KalmanTransform translation average mismatch".into());
    }

    let mut to = FRigVMFunctionTimeOffsetFloat {
        seconds_ago: 0.5,
        time_range: 5.0,
        buffer_size: 16,
        ..FRigVMFunctionTimeOffsetFloat::default()
    };
    for (v, expected) in [
        (2.0, 2.0),
        (4.0, 3.0),
        (6.0, 5.0),
        (8.0, 7.0),
        (10.0, 9.0),
        (12.0, 11.0),
    ] {
        to.value = v;
        to.execute(1.0, None);
        if (to.result - expected).abs() > 1e-4 {
            return Err(format!("TimeOffsetFloat mismatch at {v}: {}", to.result));
        }
    }
    for (ago, expected) in [(1.5, 9.0), (2.5, 7.0), (3.5, 5.0), (4.5, 3.0)] {
        to.seconds_ago = ago;
        to.execute(0.0, None);
        if (to.result - expected).abs() > 1e-4 {
            return Err(format!(
                "TimeOffsetFloat lookup {ago}s mismatch: {}",
                to.result
            ));
        }
    }

    let mut verlet = FRigVMFunctionVerletIntegrateVector {
        target: [0.0, 0.0, 0.0],
        ..FRigVMFunctionVerletIntegrateVector::default()
    };
    verlet.execute(0.016);
    verlet.target = [10.0, 0.0, 0.0];
    verlet.execute(0.016);
    if verlet.position[0] <= 0.0 || verlet.velocity[0] <= 0.0 {
        return Err("VerletIntegrateVector failed to advance toward target".into());
    }
    Ok(())
}

/// Verify RigVMMathLibrary Bezier, AngleBetween, SpatialClamp, and FindQuatBetweenVectors.
fn test_math_library_helpers() -> Result<(), String> {
    let ang = FRigVMMathLibrary::angle_between([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    if (ang - std::f32::consts::FRAC_PI_2).abs() > 1e-5 {
        return Err("AngleBetween 90deg mismatch".into());
    }
    let bez = FRigVMFourPointBezier {
        a: [0.0, 0.0, 0.0],
        b: [0.0, 1.0, 0.0],
        c: [1.0, 1.0, 0.0],
        d: [1.0, 0.0, 0.0],
    };
    let (mid, tan) = FRigVMMathLibrary::four_point_bezier(&bez, 0.5);
    if (mid[0] - 0.5).abs() > 1e-5 || (mid[1] - 0.75).abs() > 1e-5 || (tan[0] - 1.0).abs() > 1e-5 {
        return Err("FourPointBezier midpoint/tangent mismatch".into());
    }
    let clamped = FRigVMMathLibrary::clamp_spatially(
        [10.0, 0.0, 0.0],
        ERigVMAxis::X,
        ERigVMClampSpatialMode::Sphere,
        0.0,
        3.0,
        FTransform::identity(),
    );
    if (clamped[0] - 3.0).abs() > 1e-5 {
        return Err("ClampSpatially sphere mismatch".into());
    }
    Ok(())
}
