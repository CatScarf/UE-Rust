#[path = "niagara_gpu_profiler_and_debug_hud.rs"]
mod niagara_gpu_profiler_and_debug_hud;
use niagara::niagara_collision_impl::{
    ENiagaraCollisionChannel, FNiagaraLineTraceHit, FNiagaraPhysMaterialSample,
};
use niagara::niagara_data_interface_collision_query_impl as cq_di;
use niagara::niagara_data_interface_spline_impl as spline_di;
use ue_core::transform::{FQuat, FTransform};

/// Execute unit tests for UNiagaraDataInterfaceSpline and UNiagaraDataInterfaceCollisionQuery.
pub fn run() -> Result<(), String> {
    test_spline_di_exact_lut_and_closest_point()?;
    test_collision_query_di_sync_and_async_pipeline()?;
    niagara_gpu_profiler_and_debug_hud::run()?;
    Ok(())
}

/// Verify Spline DI exact vs LUT sampling, world transform, GPU proxy sync, and closest unit U.
fn test_spline_di_exact_lut_and_closest_point() -> Result<(), String> {
    let p0 = spline_di::FNiagaraSplineControlPoint {
        in_val: 0.0,
        position: [0.0, 0.0, 0.0],
        arrive_tangent: [100.0, 0.0, 0.0],
        leave_tangent: [100.0, 0.0, 0.0],
        scale: [1.0, 1.0, 1.0],
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
    };
    let p1 = spline_di::FNiagaraSplineControlPoint {
        in_val: 1.0,
        position: [100.0, 0.0, 0.0],
        arrive_tangent: [100.0, 0.0, 0.0],
        leave_tangent: [100.0, 0.0, 0.0],
        scale: [2.0, 2.0, 2.0],
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
    };
    let curves = spline_di::FNiagaraSplineCurves::from_points(vec![p0, p1], 1);
    if (curves.spline_length - 100.0).abs() > 0.1 {
        return Err(format!("Spline length mismatch: {}", curves.spline_length));
    }

    let mut di = spline_di::UNiagaraDataInterfaceSpline {
        use_lut: true,
        num_lut_steps: 64,
        ..Default::default()
    };
    let mut inst = spline_di::FNdiSplineInstanceData::default();
    let xf = FTransform {
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        translation: [10.0, 20.0, 30.0],
        scale: [1.0, 1.0, 1.0],
    };
    di.per_instance_tick(7, &mut inst, Some(501), xf, Some(&curves), true);

    let mid_local = di.sample_position_by_unit_distance(&inst, 0.5, false);
    let mid_world = di.sample_position_by_unit_distance(&inst, 0.5, true);
    if (mid_local[0] - 50.0).abs() > 1.0
        || (mid_world[0] - 60.0).abs() > 1.0
        || (mid_world[1] - 20.0).abs() > 1e-4
    {
        return Err(format!(
            "Spline LUT sample mismatch: local={mid_local:?} world={mid_world:?}"
        ));
    }

    let closest_u = inst.find_closest_unit_distance_ws([85.0, 20.0, 30.0], true);
    if (closest_u - 0.75).abs() > 0.03 {
        return Err(format!("Spline closest U mismatch: {closest_u}"));
    }
    let dir = inst.get_direction_at_distance(
        50.0,
        spline_di::ENiagaraSplineCoordinateSpace::Local,
        false,
    );
    if (dir[0] - 1.0).abs() > 1e-4 {
        return Err(format!("Spline direction mismatch: {dir:?}"));
    }
    if di.proxy_data_rt.get(&7).map(|p| p.positions_lut.len()) != Some(64)
        || !di.supports_function_hlsl("FindClosestUnitDistanceFromPositionWS")
    {
        return Err("Spline GPU proxy LUT sync mismatch".to_string());
    }
    Ok(())
}

/// Verify CollisionQuery DI sync/async CPU traces, LWC offset roundtrip, and distance field validation.
fn test_collision_query_di_sync_and_async_pipeline() -> Result<(), String> {
    let di = cq_di::UNiagaraDataInterfaceCollisionQuery {
        mesh_distance_fields_enabled: false,
    };
    if di
        .validate_function(cq_di::QUERY_MESH_DISTANCE_FIELD_GPU_NAME)
        .is_none()
        || !di.supports_function_hlsl(cq_di::QUERY_SCENE_DEPTH_GPU_NAME)
        || !cq_di::UNiagaraDataInterfaceCollisionQuery::has_cpu_collision_queries(&[
            cq_di::PERFORM_COLLISION_QUERY_ASYNC_CPU_NAME,
        ])
    {
        return Err("CollisionQuery DI validation/HLSL/tag checks failed".to_string());
    }

    let mut inst = di.init_per_instance_data(42, [1000.0, 0.0, 0.0]);
    let sync_inputs = [
        cq_di::FCollisionQueryCpuInput {
            previous_frame_query_id: 0,
            start_pos_sim: [0.0, 0.0, 50.0],
            end_pos_sim: [0.0, 0.0, -50.0],
            trace_channel: ENiagaraCollisionChannel::WorldStatic,
            skip_trace: false,
            trace_complex: true,
        },
        cq_di::FCollisionQueryCpuInput {
            previous_frame_query_id: 0,
            start_pos_sim: [0.0, 0.0, 50.0],
            end_pos_sim: [0.0, 0.0, -50.0],
            trace_channel: ENiagaraCollisionChannel::WorldStatic,
            skip_trace: true,
            trace_complex: false,
        },
    ];
    let sync_out = di.perform_query_sync_cpu(&inst, &sync_inputs, |start_ws, _end_ws, _ch, _c| {
        Some(FNiagaraLineTraceHit {
            blocking_hit: true,
            start_penetrating: false,
            impact_point: [start_ws[0], 0.0, 0.0],
            impact_normal: [0.0, 0.0, 1.0],
            phys_material: Some(FNiagaraPhysMaterialSample {
                surface_type: 5,
                friction: 0.8,
                restitution: 0.2,
            }),
        })
    });
    if !sync_out[0].collision_valid
        || sync_out[0].collision_pos_sim[0].abs() > 1e-4
        || sync_out[0].physical_material_idx != 5
        || sync_out[1].collision_valid
    {
        return Err(format!("CollisionQuery sync CPU mismatch: {sync_out:?}"));
    }

    // Frame 1: submit async trace
    let f1_out = di.perform_query_async_cpu(&mut inst, &sync_inputs[..1]);
    if f1_out[0].next_frame_query_id != 1 || f1_out[0].collision_valid {
        return Err("CollisionQuery async frame 1 ID mismatch".to_string());
    }
    di.per_instance_tick_post_simulate(&mut inst, |_t, i| (i as u64) + 100);
    di.per_instance_tick(&mut inst, |handle| {
        if handle == 100 {
            Some(vec![FNiagaraLineTraceHit {
                blocking_hit: true,
                start_penetrating: true,
                impact_point: [1005.0, 0.0, 0.0],
                impact_normal: [0.0, 1.0, 0.0],
                phys_material: None,
            }])
        } else {
            None
        }
    });

    // Frame 2: retrieve frame 1 hit using 1-based previous_frame_query_id = 1
    let mut f2_inp = sync_inputs[0];
    f2_inp.previous_frame_query_id = f1_out[0].next_frame_query_id;
    let f2_out = di.perform_query_async_cpu(&mut inst, &[f2_inp]);
    if !f2_out[0].collision_valid
        || !f2_out[0].inside_mesh
        || (f2_out[0].collision_pos_sim[0] - 5.0).abs() > 1e-4
    {
        return Err(format!(
            "CollisionQuery async frame 2 hit mismatch: {f2_out:?}"
        ));
    }
    Ok(())
}
