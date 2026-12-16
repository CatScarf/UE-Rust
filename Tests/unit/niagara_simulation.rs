use niagara::compiled_data as compiled;
use niagara::curve::UNiagaraDataInterfaceCurve;
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_data_interface_spline as spline_mod;
use niagara::niagara_data_interface_vector_curve::FCurveKey;
use niagara::niagara_data_interface_vector4_curve::UNiagaraDataInterfaceVector4Curve;
use niagara::niagara_effect_type as effect_type;
use niagara::niagara_light_renderer_properties as light_props;
use niagara::niagara_renderer_lights as lights;
use niagara::niagara_system_simulation as sim;
use niagara::vector_vm as vm;
use std::sync::Arc;
use ue_core::transform::{FQuat, FTransform};

const KEEP_ALL: u32 = 0x8000_0000;

/// Execute a 1-float-input, `num_outputs`-float-output external function via real VectorVM bytecode.
fn run_ext_fn_1_to_k(
    in0: &[f32],
    num_outputs: usize,
    ext_fn: vm::FVMExternalFunction,
) -> Result<Vec<Vec<f32>>, String> {
    let instances = in0.len();
    let num_temps = num_outputs;
    let constants = vec![KEEP_ALL];
    let keep_reg = num_temps as u16;
    let input_reg = (num_temps + constants.len()) as u16;
    let output_base = (input_reg as usize) + 2;

    let mut bytecode = Vec::new();
    bytecode.push(vm::EVectorVMOp::acquireindex as u8);
    bytecode.extend_from_slice(&keep_reg.to_le_bytes());
    bytecode.push(0);
    bytecode.push(vm::EVectorVMOp::external_func_call as u8);
    bytecode.extend_from_slice(&0u16.to_le_bytes());
    bytecode.extend_from_slice(&input_reg.to_le_bytes());
    for out_idx in 0..num_outputs {
        bytecode.extend_from_slice(&(out_idx as u16).to_le_bytes());
    }
    for out_idx in 0..num_outputs {
        bytecode.push(vm::EVectorVMOp::outputdata_float as u8);
        bytecode.push(1);
        bytecode.push(0);
        bytecode.extend_from_slice(&(out_idx as u16).to_le_bytes());
        bytecode.extend_from_slice(&((output_base + out_idx) as u16).to_le_bytes());
    }
    bytecode.push(vm::EVectorVMOp::done as u8);
    bytecode.extend_from_slice(&[0u8; 8]);

    let program = vm::optimized_program::FVectorVMOptimizedProgram {
        bytecode,
        const_remap: vec![0],
        input_remap_table: vec![0],
        input_data_set_offsets: vec![0, 1, 1, 1, 1, 1, 1, 0],
        output_remap_data_set_idx: vec![0; num_outputs],
        output_remap_data_type: vec![0; num_outputs],
        output_remap_dst: (0..num_outputs as u16).collect(),
        ext_fn_num_inputs: vec![1],
        ext_fn_num_outputs: vec![num_outputs as i32],
        max_output_data_set: 1,
        num_consts_alloced: 1,
        num_temp_registers: num_temps as u32,
        num_no_advance_inputs: 0,
        num_output_instructions: num_outputs as u16,
        max_ext_fn_registers: (1 + num_outputs) as u32,
        num_dummy_regs_req: 0,
        max_ext_fn_used: 0,
        flags: 1,
    };
    let ext_table = [vm::types::FVectorVMExtFunctionData {
        function: None,
        num_inputs: 1,
        num_outputs: num_outputs as i32,
    }];
    let context = vm::bridge::freeze_optimized_program(&program, &ext_table, 0)?;
    let mut state = vm::runtime::alloc_vector_vm_state(
        &context,
        vm::runtime::EContextDataVerification::Verify,
    )?;

    let padded = ((instances + 3) & !3) + 8;
    let mut in_col = vec![0u32; padded];
    for (dst, src) in in_col.iter_mut().zip(in0.iter()) {
        *dst = src.to_bits();
    }
    let out_cols = vec![vec![0u32; padded]; num_outputs];
    let mut data_sets = vec![vm::FDataSetMeta::new(
        vec![in_col],
        out_cols,
        [0, 1, 1],
        [0, num_outputs as u32, num_outputs as u32],
    )];
    let const_table = [vm::FVectorVMConstantTable { data: constants }];
    let ext_functions = [ext_fn];
    let empty_ptrs: [vm::FVMUserPtr; 0] = [];
    {
        let mut exec_ctx = vm::types::FVectorVMExecContext {
            internal: vm::types::FVectorVMExecInternal::default(),
            vvm_state: &mut state,
            data_sets: &mut data_sets,
            ext_function_table: &ext_functions,
            user_ptr_table: &empty_ptrs,
            num_instances: instances as i32,
            constant_tables: &const_table,
        };
        vm::runtime::exec_vector_vm_state(&mut exec_ctx);
    }

    Ok(data_sets[0]
        .output_registers
        .iter()
        .map(|col| {
            col[..instances]
                .iter()
                .copied()
                .map(f32::from_bits)
                .collect()
        })
        .collect())
}

/// Verify scalar and four-channel color curves plus live VectorVM external function execution.
fn verify_curves() -> Result<(), String> {
    let mut curve = UNiagaraDataInterfaceCurve::new();
    curve.curve.keys = vec![
        FCurveKey {
            time: 0.0,
            value: 0.0,
        },
        FCurveKey {
            time: 2.0,
            value: 10.0,
        },
    ];
    curve.update_lut();
    assert!((curve.sample_curve_internal(1.0) - 5.0).abs() < 0.02);
    assert!((curve.sample_curve_internal(3.0) - 10.0).abs() < 0.02);

    let mut copy = UNiagaraDataInterfaceCurve::new();
    curve.copy_to(&mut copy);
    assert!(curve.equals(&copy));

    let shared_curve = Arc::new(curve);
    let curve_fn_ref = shared_curve.clone();
    let vm_out = run_ext_fn_1_to_k(
        &[0.0, 0.5, 1.0, 2.0],
        1,
        Arc::new(move |ctx| curve_fn_ref.sample_curve(ctx)),
    )?;
    assert!((vm_out[0][0] - 0.0).abs() < 0.02);
    assert!((vm_out[0][1] - 2.5).abs() < 0.02);
    assert!((vm_out[0][2] - 5.0).abs() < 0.02);
    assert!((vm_out[0][3] - 10.0).abs() < 0.02);

    let mut rgba = UNiagaraDataInterfaceVector4Curve::new();
    rgba.x_curve.keys = vec![
        FCurveKey {
            time: 0.0,
            value: 0.0,
        },
        FCurveKey {
            time: 1.0,
            value: 1.0,
        },
    ];
    rgba.y_curve.keys = vec![
        FCurveKey {
            time: 0.0,
            value: 1.0,
        },
        FCurveKey {
            time: 1.0,
            value: 0.0,
        },
    ];
    rgba.z_curve.keys = vec![FCurveKey {
        time: 0.0,
        value: 0.5,
    }];
    rgba.w_curve.keys = vec![
        FCurveKey {
            time: 0.0,
            value: 0.2,
        },
        FCurveKey {
            time: 1.0,
            value: 0.8,
        },
    ];
    rgba.update_lut();
    let sample = rgba.sample_curve_internal(0.5);
    assert!((sample[0] - 0.5).abs() < 0.02);
    assert!((sample[1] - 0.5).abs() < 0.02);
    assert!((sample[2] - 0.5).abs() < 0.02);
    assert!((sample[3] - 0.5).abs() < 0.02);

    let shared_rgba = Arc::new(rgba);
    let rgba_fn = shared_rgba.clone();
    let vm_rgba = run_ext_fn_1_to_k(
        &[0.0, 0.5, 1.0],
        4,
        Arc::new(move |ctx| rgba_fn.sample_curve(ctx)),
    )?;
    assert!((vm_rgba[0][1] - 0.5).abs() < 0.02);
    assert!((vm_rgba[1][1] - 0.5).abs() < 0.02);
    assert!((vm_rgba[2][1] - 0.5).abs() < 0.02);
    assert!((vm_rgba[3][1] - 0.5).abs() < 0.02);
    Ok(())
}

/// Verify spline reparameterization, LUT vs analytical queries, world transforms, and VM calls.
fn verify_spline() -> Result<(), String> {
    let mut curves = spline_mod::FSplineCurves::default();
    curves.position.points = vec![
        spline_mod::FInterpCurvePointVector {
            in_val: 0.0,
            out_val: [0.0, 0.0, 0.0],
            arrive_tangent: [100.0, 0.0, 0.0],
            leave_tangent: [100.0, 0.0, 0.0],
            interp_mode: spline_mod::EInterpCurveMode::Linear,
        },
        spline_mod::FInterpCurvePointVector {
            in_val: 1.0,
            out_val: [100.0, 0.0, 0.0],
            arrive_tangent: [0.0, 100.0, 0.0],
            leave_tangent: [0.0, 100.0, 0.0],
            interp_mode: spline_mod::EInterpCurveMode::Linear,
        },
        spline_mod::FInterpCurvePointVector {
            in_val: 2.0,
            out_val: [100.0, 100.0, 0.0],
            arrive_tangent: [0.0, 100.0, 0.0],
            leave_tangent: [0.0, 100.0, 0.0],
            interp_mode: spline_mod::EInterpCurveMode::Linear,
        },
    ];
    curves.update_spline(16);
    assert!((curves.get_spline_length() - 200.0).abs() < 1.0e-3);

    let transform = FTransform {
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        translation: [10.0, 20.0, 30.0],
        scale: [1.0, 1.0, 1.0],
    };
    let mut inst = spline_mod::FNDISplineInstanceData::default();
    inst.set_spline(curves, transform, true, 257);

    let mid_direct = inst.get_location_at_distance_along_spline(
        100.0,
        spline_mod::ESplineCoordinateSpace::Local,
        false,
    );
    let mid_lut = inst.get_location_at_distance_along_spline(
        100.0,
        spline_mod::ESplineCoordinateSpace::Local,
        true,
    );
    assert!((mid_direct[0] - 100.0).abs() < 1.0e-3);
    assert!((mid_lut[0] - 100.0).abs() < 1.0);
    assert!((mid_lut[1] - 0.0).abs() < 1.0);

    let quarter_ws = inst.get_location_at_distance_along_spline(
        50.0,
        spline_mod::ESplineCoordinateSpace::World,
        false,
    );
    assert!((quarter_ws[0] - 60.0).abs() < 1.0e-2);
    assert!((quarter_ws[1] - 20.0).abs() < 1.0e-2);

    let dir_first = inst.get_direction_at_distance_along_spline(
        25.0,
        spline_mod::ESplineCoordinateSpace::Local,
        false,
    );
    assert!((dir_first[0] - 1.0).abs() < 1.0e-4);
    let dir_second = inst.get_direction_at_distance_along_spline(
        150.0,
        spline_mod::ESplineCoordinateSpace::Local,
        false,
    );
    assert!((dir_second[1] - 1.0).abs() < 1.0e-4);

    let nearest_u = inst.find_input_key_closest_to_world_location([60.0, 20.0, 30.0], false);
    assert!((nearest_u - 0.5).abs() < 0.02);

    let di = Arc::new(spline_mod::UNiagaraDataInterfaceSpline::default());
    assert_eq!(di.num_lut_steps, 256);
    let inst_arc = Arc::new(inst);
    let di_clone = di.clone();
    let inst_clone = inst_arc.clone();
    let spline_ws = run_ext_fn_1_to_k(
        &[0.25, 0.75],
        3,
        Arc::new(move |ctx| {
            di_clone.sample_spline_position_by_unit_distance(&inst_clone, true, ctx)
        }),
    )?;
    assert!((spline_ws[0][0] - 60.0).abs() < 0.02);
    assert!((spline_ws[1][1] - 70.0).abs() < 0.02);
    Ok(())
}

/// Verify `UNiagaraEffectType` linear budget ramps, distance/visibility culling, and significance handlers.
fn verify_effect_type() {
    let ramp = effect_type::FNiagaraLinearRamp::default();
    assert!((ramp.evaluate(0.25) - 1.0).abs() < 1.0e-6);
    assert!((ramp.evaluate(0.75) - 0.75).abs() < 1.0e-6);
    assert!((ramp.evaluate(1.5) - 0.5).abs() < 1.0e-6);

    let mut et = effect_type::UNiagaraEffectType {
        significance_handler: effect_type::ENiagaraSignificanceHandler::Distance,
        ..Default::default()
    };
    let settings = effect_type::FNiagaraSystemScalabilitySettings {
        b_cull_by_distance: true,
        max_distance: 1000.0,
        budget_scaling: effect_type::FNiagaraGlobalBudgetScaling {
            b_scale_max_distance_by_global_budget_use: true,
            ..Default::default()
        },
        visibility_culling: effect_type::FNiagaraSystemVisibilityCullingSettings {
            b_cull_when_not_rendered: true,
            max_time_without_render: 2.0,
            ..Default::default()
        },
        ..Default::default()
    };
    et.system_scalability_settings.push(settings);

    let near = effect_type::FNiagaraScalabilityManagedEntry {
        lod_distance: 400.0,
        age: 1.0,
        ..Default::default()
    };
    let far_under_budget = effect_type::FNiagaraScalabilityManagedEntry {
        lod_distance: 600.0,
        age: 2.0,
        ..Default::default()
    };
    let s0 = et.evaluate_culling(&near, 2, 1.0);
    let s1 = et.evaluate_culling(&far_under_budget, 2, 1.0);
    assert!(!s0.b_culled);
    assert!(s1.b_culled_by_distance);

    let sys_data = [effect_type::FNiagaraScalabilitySystemData {
        b_needs_significance_for_active_or_dirty: true,
        b_needs_significance_for_culled: false,
    }];
    let mut sorted = Vec::new();
    let entries = [near, far_under_budget];
    let mut states = [s0, s1];
    et.significance_handler
        .calculate_significance(&entries, &mut states, &sys_data, &mut sorted);
    assert!(states[0].significance > 0.0);
    assert_eq!(states[1].significance, 0.0);
    assert_eq!(sorted, vec![0, 1]);
    states[1].b_previous_culled = true;
    et.significance_handler
        .calculate_significance(&entries, &mut states, &sys_data, &mut sorted);
    assert_eq!(sorted, vec![0]);
}

/// Verify particle light extraction across DataBuffer particle columns, emitter mode, and owner scaling.
fn verify_lights() {
    let mut dataset = FNiagaraDataSet::new();
    let mut compiled = compiled::FNiagaraDataSetCompiledData::default();
    for i in [0usize, 3] {
        let mut layout = compiled::FNiagaraVariableLayoutInfo::default();
        layout.layout_info = compiled::FNiagaraTypeLayoutInfo {
            float_components: if i == 0 { 3 } else { 1 },
            ..Default::default()
        };
        let _ = layout.set_float_component_start(i as u32);
        let var_name = if i == 0 { "Position" } else { "LightRadius" };
        compiled.variables.push(compiled::FNiagaraVariableBase {
            name: var_name.to_string(),
            type_name: "float".to_string(),
            layout_info: layout.layout_info,
        });
        compiled.variable_layouts.push(layout);
    }
    let mut en_layout = compiled::FNiagaraVariableLayoutInfo::default();
    en_layout.layout_info = compiled::FNiagaraTypeLayoutInfo {
        int32_components: 1,
        ..Default::default()
    };
    let _ = en_layout.set_int32_component_start(0);
    compiled.variables.push(compiled::FNiagaraVariableBase {
        name: "LightRenderingEnabled".to_string(),
        type_name: "int32".to_string(),
        layout_info: en_layout.layout_info,
    });
    compiled.variable_layouts.push(en_layout);
    compiled.total_float_components = 4;
    compiled.total_int32_components = 1;
    dataset.init(Some(Arc::new(compiled)), 1);
    let _ = dataset.begin_simulate(true);
    let _ = dataset.allocate(2, false);
    if let Some(buf) = dataset.get_destination_data_mut() {
        buf.set_num_instances(2);
        for (comp, vals) in [
            (0, [10.0f32, 20.0]),
            (1, [0.0f32, 5.0]),
            (2, [0.0f32, 0.0]),
            (3, [150.0f32, 250.0]),
        ] {
            if let Some(col) = buf.get_float_component_mut(comp) {
                col[0] = vals[0].to_bits();
                col[1] = vals[1].to_bits();
            }
        }
        if let Some(en) = buf.get_int32_component_mut(0) {
            en[0] = u32::MAX;
            en[1] = 0;
        }
    }
    let _ = dataset.end_simulate(true);

    let props = light_props::UNiagaraLightRendererProperties {
        radius_owner_scale_mode: light_props::ENiagaraLightRadiusOwnerScaleMode::MaxAxis,
        b_use_inverse_squared_falloff: false,
        default_exponent: 2.5,
        ..Default::default()
    };
    let owner = FTransform {
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        translation: [100.0, 0.0, 0.0],
        scale: [1.0, 2.0, 1.5],
    };
    let mut renderer = lights::FNiagaraRendererLights::new();
    renderer.dynamic_data_render =
        renderer.generate_dynamic_data(&props, dataset.get_current_data(), owner, owner, 0.5, 7);
    let mut array = lights::FSimpleLightArray::default();
    renderer.gather_simple_lights(&mut array);
    assert_eq!(array.instance_data.len(), 1);
    assert!((array.instance_data[0].radius - 300.0).abs() < 1.0e-3);
    assert!((array.instance_data[0].exponent - 2.5).abs() < 1.0e-5);
    assert!((array.per_view_data[0].position[0] - 110.0).abs() < 1.0e-5);
}

/// Verify `FNiagaraSystemSimulation` lifecycle, SlotMap swaps, pause/resume, fixed tick, and culling.
fn verify_system_simulation() -> Result<(), String> {
    let mut system = niagara::UNiagaraSystem::empty();
    let mut et = effect_type::UNiagaraEffectType {
        cull_reaction: effect_type::ENiagaraCullReaction::DeactivateResume,
        ..Default::default()
    };
    let settings = effect_type::FNiagaraSystemScalabilitySettings {
        b_cull_by_distance: true,
        max_distance: 500.0,
        ..Default::default()
    };
    et.system_scalability_settings.push(settings);
    system.effect_type = Some(et);
    system
        .light_renderers
        .push(light_props::UNiagaraLightRendererProperties {
            source_mode: light_props::ENiagaraRendererSourceDataMode::Emitter,
            default_radius: 120.0,
            ..Default::default()
        });
    let sys_arc = Arc::new(system);

    let inst_near = niagara::FNiagaraSystemInstance::new(
        sys_arc.clone(),
        FTransform {
            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
            translation: [100.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
        true,
        false,
    );
    let inst_far = niagara::FNiagaraSystemInstance::new(
        sys_arc.clone(),
        FTransform {
            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
            translation: [900.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
        true,
        false,
    );
    let mut lights_out = lights::FSimpleLightArray::default();
    inst_near.gather_lights(0, 0.016, &mut lights_out)?;
    assert_eq!(lights_out.instance_data.len(), 1);
    assert!((lights_out.per_view_data[0].position[0] - 100.0).abs() < 1.0e-5);

    let mut simulation = sim::FNiagaraSystemSimulation::new(sys_arc, false);
    simulation.fixed_tick = sim::FNiagaraFixedTickSettings {
        b_has_fixed_tick_delta: true,
        fixed_tick_delta_time: 0.02,
        max_tick_substeps: 4,
        max_delta_time: None,
    };
    let k0 = simulation.add_system_instance(inst_near)?;
    let k1 = simulation.add_system_instance(inst_far)?;
    assert_eq!(
        simulation
            .get_system_instances(sim::ENiagaraSystemInstanceState::PendingSpawn)
            .len(),
        2
    );

    simulation.spawn_game_thread(0.0)?;
    assert_eq!(
        simulation
            .get_system_instances(sim::ENiagaraSystemInstanceState::Running)
            .len(),
        2
    );
    assert_eq!(
        simulation
            .main_data_set
            .get_current_data()
            .map_or(0, |b| b.get_num_instances()),
        2
    );

    simulation.tick_game_thread(0.05)?;
    assert_eq!(simulation.tick_info.tick_count, 2);
    let slot0 = simulation
        .get_instance_slot(k0)
        .ok_or("Missing near instance slot")?;
    assert!((slot0.age - 0.04).abs() < 1.0e-5);

    simulation.pause_instance(k0, true)?;
    assert_eq!(
        simulation
            .get_system_instances(sim::ENiagaraSystemInstanceState::Paused)
            .len(),
        1
    );
    assert_eq!(
        simulation
            .get_system_instances(sim::ENiagaraSystemInstanceState::Running)
            .len(),
        1
    );
    let slot1 = simulation
        .get_instance_slot(k1)
        .ok_or("Missing swapped instance slot")?;
    assert_eq!(slot1.list_index, 0);
    assert_eq!(slot1.dataset_index, 0);

    simulation.pause_instance(k0, false)?;
    let culled = simulation.evaluate_scalability([0.0, 0.0, 0.0], 0.0);
    assert_eq!(culled, 1);
    assert_eq!(
        simulation.get_instance_slot(k1).map(|s| s.state),
        Some(sim::ENiagaraSystemInstanceState::Paused)
    );
    assert!(simulation.remove_system_instance(k0));
    assert!(simulation.remove_system_instance(k1));
    assert!(
        simulation
            .get_system_instances(sim::ENiagaraSystemInstanceState::Running)
            .is_empty()
    );
    Ok(())
}

/// Run all Niagara curve, spline, scalability, light renderer, and system simulation unit tests.
pub fn run() -> Result<(), String> {
    verify_curves()?;
    verify_spline()?;
    verify_effect_type();
    verify_lights();
    verify_system_simulation()?;
    Ok(())
}
