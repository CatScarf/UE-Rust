use niagara::niagara_debug_draw::UNiagaraDataInterfaceDebugDraw;
use niagara::niagara_renderer_material_parameters::{
    EMaterialParameterKind, FNiagaraMaterialParamMap, FNiagaraMaterialParamValue,
    FNiagaraRendererMaterialParameters,
};
use niagara::niagara_scene_capture_2d::{
    ENDISceneCapture2DOffsetMode, ENDISceneCapture2DSourceMode, ESceneCaptureProjectionType,
    UNiagaraDataInterfaceSceneCapture2D,
};
use niagara::niagara_stateless_emitter_instance::{
    ENiagaraStatelessExecutionState, FNiagaraStatelessEmitterConfig,
    FNiagaraStatelessEmitterInstance, FStatelessBurstSpec, FStatelessSpawnRateSpec,
};
use niagara::niagara_uobject_property_reader as uobj_reader;

/// Verify `FNiagaraRendererMaterialParameters` bindings, static switches, hashing, and evaluation.
fn test_renderer_material_parameters() -> Result<(), String> {
    let mut params = FNiagaraRendererMaterialParameters::default();
    params.find_or_add_constant("Opacity", FNiagaraMaterialParamValue::Scalar(0.5));
    let p_tint = params.find_or_add_parameter("Tint", FNiagaraMaterialParamValue::Vector([1.0; 4]));
    p_tint.bound_parameter_name = Some("User.TintColor".to_string());
    params.find_or_add_constant(
        "UseEmissive",
        FNiagaraMaterialParamValue::StaticSwitch(true),
    );

    if !params.has_any_bindings()
        || !params.has_any_static_switches()
        || !params.update_bound_parameters_hash()
        || params.update_bound_parameters_hash()
    {
        return Err("MaterialParameters binding/switch/hash tracking failed".to_string());
    }
    let mut live_store = FNiagaraMaterialParamMap::new();
    live_store.insert(
        "User.TintColor".to_string(),
        FNiagaraMaterialParamValue::Vector([0.2, 0.4, 0.8, 1.0]),
    );
    let resolved = params.evaluate_dynamic_overrides(&live_store);
    if resolved.get("Opacity") != Some(&FNiagaraMaterialParamValue::Scalar(0.5))
        || resolved.get("Tint") != Some(&FNiagaraMaterialParamValue::Vector([0.2, 0.4, 0.8, 1.0]))
        || resolved.contains_key("UseEmissive")
        || FNiagaraMaterialParamValue::Scalar(1.0).kind() != EMaterialParameterKind::Scalar
    {
        return Err("MaterialParameters dynamic evaluation mismatch".to_string());
    }
    Ok(())
}

/// Verify `UNiagaraDataInterfaceSceneCapture2D`, `UNiagaraDataInterfaceUObjectPropertyReader`, and `UNiagaraDataInterfaceDebugDraw`.
fn test_scene_capture_uobject_reader_and_debug_draw() -> Result<(), String> {
    // 1. SceneCapture2D auto-move, capture-on-movement, and projection
    let mut sc = UNiagaraDataInterfaceSceneCapture2D {
        source_mode: ENDISceneCapture2DSourceMode::Managed,
        b_auto_move_with_component: true,
        auto_move_offset_location_mode: ENDISceneCapture2DOffsetMode::RelativeWorld,
        auto_move_offset_location: [0.0, 0.0, 10.0],
        managed_texture_size: [256, 256],
        managed_projection_type: ESceneCaptureProjectionType::Perspective,
        managed_fov_angle: 90.0,
        b_managed_capture_every_frame: false,
        b_managed_capture_on_movement: true,
        ..Default::default()
    };
    let mut sc_inst = sc.init_per_instance_data();
    let cap1 = sc.per_instance_tick(&mut sc_inst, [0.0, 0.0, 0.0], [0.0; 3]);
    let cap2 = sc.per_instance_tick(&mut sc_inst, [0.0, 0.0, 0.0], [0.0; 3]);
    sc.set_managed_show_only_actors(vec![42]);
    let cap3 = sc.per_instance_tick(&mut sc_inst, [0.0, 0.0, 0.0], [0.0; 3]);
    let uv = sc_inst
        .project_world_to_uv([10.0, 10.0, 10.0])
        .ok_or_else(|| "SceneCapture2D projection returned None".to_string())?;
    if !cap1
        || cap2
        || !cap3
        || sc_inst.captures_triggered != 2
        || (uv[0] - 1.0).abs() > 1e-4
        || (uv[1] - 0.5).abs() > 1e-4
    {
        return Err(format!(
            "SceneCapture2D trigger or projection mismatch: uv={uv:?}"
        ));
    }

    // 2. UObjectPropertyReader source precedence, property remap, and transform inverse
    let mut reader = uobj_reader::UNiagaraDataInterfaceUObjectPropertyReader {
        source_mode: uobj_reader::ENDIObjectPropertyReaderSourceMode::BindingThenAttachParent,
        ..Default::default()
    };
    reader.set_property_remap("Intensity", "LightBrightness");
    let mut parent_bag = uobj_reader::FUObjectPropertyBag {
        object_name: "PointLight".to_string(),
        transform: Some(uobj_reader::FUObjectTransform {
            location: [10.0, -4.0, 2.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [2.0, 2.0, 2.0],
        }),
        ..Default::default()
    };
    parent_bag.set_property(
        "LightBrightness",
        uobj_reader::FUObjectPropertyValue::Float(500.0),
    );
    let sources = uobj_reader::FUObjectPropertySources {
        attach_parent: Some(&parent_bag),
        ..Default::default()
    };
    let inv = reader
        .get_component_inv_transform(&sources)
        .ok_or_else(|| "Missing inverse transform".to_string())?;
    if reader.read_property(&sources, "Intensity")
        != Some(uobj_reader::FUObjectPropertyValue::Float(500.0))
        || (inv.location[0] - (-5.0)).abs() > 1e-4
        || (inv.scale[0] - 0.5).abs() > 1e-4
    {
        return Err("UObjectPropertyReader remap or inverse transform failed".to_string());
    }

    // 3. DebugDraw budget cap, box/axes/circle emission, and per-frame clear
    let dd = UNiagaraDataInterfaceDebugDraw {
        override_max_line_instances: 16,
    };
    let mut dd_inst = dd.init_per_instance_data();
    let box_edges = dd_inst.add_box([0.0; 3], [1.0; 3], [1.0; 4]);
    let axes = dd_inst.add_coordinate_system([0.0; 3], 5.0);
    let circle = dd_inst.add_circle([0.0; 3], 2.0, 8, [0.0, 1.0, 0.0, 1.0]);
    if box_edges != 12 || axes != 3 || circle != 1 || dd_inst.dropped_lines != 7 {
        return Err("DebugDraw line budget enforcement mismatch".to_string());
    }
    dd.per_instance_tick(&mut dd_inst);
    if !dd_inst.lines.is_empty() || dd_inst.dropped_lines != 0 {
        return Err("DebugDraw pre-simulate tick did not clear lines".to_string());
    }
    Ok(())
}

/// Verify `FNiagaraStatelessEmitterInstance` burst+rate spawn intervals, loop rollover, expiry, and completion.
fn test_stateless_emitter_instance() -> Result<(), String> {
    let cfg = FNiagaraStatelessEmitterConfig {
        loop_duration: 1.0,
        loop_delay: 0.0,
        max_loop_count: 2,
        max_particle_lifetime: 0.5,
        bursts: vec![FStatelessBurstSpec {
            spawn_time: 0.0,
            count: 10,
        }],
        spawn_rates: vec![FStatelessSpawnRateSpec {
            rate_per_second: 20.0,
            probability: 1.0,
        }],
    };
    let mut em = FNiagaraStatelessEmitterInstance::new(cfg, 12345);
    em.tick(0.25);
    // At t=0.25: 10 burst + ceil(0.25 * 20) = 15 live particles
    if em.get_num_particles() != 15 || em.execution_state != ENiagaraStatelessExecutionState::Active
    {
        return Err(format!(
            "Stateless emitter live count at t=0.25 mismatch: {}",
            em.get_num_particles()
        ));
    }
    // Advance past loop 1 (t=1.05): loop 2 starts with new burst + rate; loop 1 burst expired
    em.tick(0.8);
    if em.loop_count != 1 || em.execution_state != ENiagaraStatelessExecutionState::Active {
        return Err("Stateless emitter failed loop 1 -> 2 rollover".to_string());
    }
    // Advance past loop 2 + max lifetime (t=2.6): all particles expired -> Complete
    em.tick(1.55);
    if em.get_num_particles() != 0
        || em.execution_state != ENiagaraStatelessExecutionState::Complete
        || !em.handle_completion(false)
    {
        return Err("Stateless emitter did not transition to Complete after expiry".to_string());
    }
    Ok(())
}

/// Run all Batch 17 Niagara MaterialParameters, SceneCapture2D, UObjectPropertyReader, DebugDraw, and StatelessEmitterInstance tests.
pub fn run() -> Result<(), String> {
    test_renderer_material_parameters()?;
    test_scene_capture_uobject_reader_and_debug_draw()?;
    test_stateless_emitter_instance()?;
    niagara_component_and_script::run()?;
    Ok(())
}

#[path = "niagara_component_and_script.rs"]
mod niagara_component_and_script;
