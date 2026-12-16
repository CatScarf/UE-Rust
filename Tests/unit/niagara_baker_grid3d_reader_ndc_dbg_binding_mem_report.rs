#[path = "niagara_stateless_expressions.rs"]
mod niagara_stateless_expressions;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::niagara_baker_settings as baker;
use niagara::niagara_data_channel::{
    ETickingGroup, FNiagaraDataChannelNamedVariable, UNiagaraDataChannel,
};
use niagara::niagara_data_channel_debug_utilities as ndc_dbg;
use niagara::niagara_data_channel_variable::FNiagaraTypeDefinition;
use niagara::niagara_data_interface_grid3d_collection_reader as g3d_reader;
use niagara::niagara_parameter_binding as param_bind;
use niagara::niagara_system_mem_report as mem_report;

/// Execute unit tests for BakerSettings, Grid3DCollectionReader, NDCDebugUtilities, ParameterBinding, and MemReport.
pub fn run() -> Result<(), String> {
    test_baker_settings()?;
    test_grid3d_collection_reader()?;
    test_ndc_debug_utilities()?;
    test_parameter_binding()?;
    test_system_mem_report()?;
    niagara_stateless_expressions::run()?;
    Ok(())
}

/// Verify UNiagaraBakerSettings cameras, atlas layout, frame rate/count sync, looping indices, and legacy migration.
fn test_baker_settings() -> Result<(), String> {
    let mut cfg = baker::UNiagaraBakerSettings::default();
    if cfg.camera_settings.len() != baker::ENiagaraBakerViewMode::NUM
        || cfg.get_frames_per_dimension() != [8, 8]
    {
        return Err("BakerSettings default cameras or atlas grid mismatch".to_string());
    }
    cfg.set_start_seconds(-5.0);
    cfg.set_end_seconds(2.0);
    cfg.set_frame_rate(30.0);
    if cfg.start_seconds != 0.0 || cfg.num_frames != 60 {
        return Err("BakerSettings start/framerate calculation mismatch".to_string());
    }
    cfg.set_num_frames(30);
    if (cfg.duration_seconds - 1.0).abs() > 1e-4 {
        return Err("SetNumFrames did not preserve frame rate".to_string());
    }

    let loop_idx = cfg.get_output_frame_indices(0, 1.5);
    if loop_idx.frame_index_a != 15 || loop_idx.frame_index_b != 16 {
        return Err(format!("Looping frame index mismatch: {loop_idx:?}"));
    }
    cfg.preview_looping = false;
    let clamped_idx = cfg.get_output_frame_indices(0, 5.0);
    if clamped_idx.frame_index_a != 29 || clamped_idx.frame_index_b != 29 {
        return Err(format!("Clamped frame index mismatch: {clamped_idx:?}"));
    }

    cfg.current_camera_index = baker::ENiagaraBakerViewMode::OrthoTop as usize;
    if cfg.get_viewport_matrix()[2][2] != -1.0 {
        return Err("OrthoTop viewport matrix mismatch".to_string());
    }
    cfg.frames_per_dimension = [4, 3];
    cfg.post_load_migrate(
        &[baker::FNiagaraBakerTextureSettingsDeprecated {
            output_name: "Albedo".to_string(),
            source_binding: "BaseColor".to_string(),
            use_frame_size: true,
            frame_size: [64, 64],
            texture_size: [0, 0],
            generated_package_path: Some("/Game/FX/T_Albedo".to_string()),
        }],
        true,
    );
    if cfg.num_frames != 12
        || cfg.outputs[0].atlas_texture_size != [256, 192]
        || cfg.outputs[0].output_name != "Albedo"
    {
        return Err("BakerSettings legacy migration mismatch".to_string());
    }
    Ok(())
}

/// Verify Grid3DCollectionReader emitter/DI resolution, RGBA mismatch rejection, late tick bind, and function filter.
fn test_grid3d_collection_reader() -> Result<(), String> {
    let mut reader = g3d_reader::UNiagaraDataInterfaceGrid3DCollectionReader {
        emitter_name: "FluidSim".to_string(),
        di_name: "Grid3D".to_string(),
        num_named_attrib_channels: 1,
        reader_expects_rgba_texture: true,
        ..Default::default()
    };
    let mismatch_target = vec![g3d_reader::FGrid3DCollectionTargetDescriptor {
        unique_emitter_name: "FluidSim".to_string(),
        compile_name: "Emitter.Grid3D".to_string(),
        proxy_id: 99,
        uses_rgba_texture: false,
        instance_initialized: true,
    }];
    if reader.init_per_instance_data(1, &mismatch_target).is_ok() {
        return Err("Expected RGBA grid mismatch error".to_string());
    }

    let deferred_target = vec![g3d_reader::FGrid3DCollectionTargetDescriptor {
        unique_emitter_name: "FluidSim".to_string(),
        compile_name: "Emitter.Grid3D".to_string(),
        proxy_id: 99,
        uses_rgba_texture: true,
        instance_initialized: false,
    }];
    reader.init_per_instance_data(1, &deferred_target)?;
    reader.per_instance_tick_post_simulate(1, true, true)?;
    if reader.instances_rt.get(&1) != Some(&99) {
        return Err("Reader render-thread proxy binding missing".to_string());
    }

    let mut fns = vec![
        "GetFloatValue".to_string(),
        "SetFloatValue".to_string(),
        "ClearCell".to_string(),
        "SampleGrid".to_string(),
    ];
    g3d_reader::UNiagaraDataInterfaceGrid3DCollectionReader::filter_reader_functions(&mut fns);
    if fns != vec!["GetFloatValue", "SampleGrid"] {
        return Err(format!("Reader function filter mismatch: {fns:?}"));
    }
    reader.destroy_per_instance_data(1);
    Ok(())
}

/// Verify NDCDebugUtilities ring-buffer capture, output log formatting, and GameData JSON serialization.
fn test_ndc_debug_utilities() -> Result<(), String> {
    let ch = UNiagaraDataChannel::new(
        1,
        "NDC_Events",
        vec![
            FNiagaraDataChannelNamedVariable::new("Intensity", FNiagaraTypeDefinition::Float),
            FNiagaraDataChannelNamedVariable::new("Pos", FNiagaraTypeDefinition::Vector),
        ],
    );
    let mut gd = ch.create_game_data();
    gd.set_num(1);
    gd.write_double("Intensity", 0, 2.5);
    gd.write_vector("Pos", 0, [1.0, 2.0, 3.0]);

    let mut dbg = ndc_dbg::FNiagaraDataChannelDebugUtilities {
        log_writes_to_output_log: 2,
        frame_data_to_capture: 2,
        ..Default::default()
    };
    for frame in 10..=12 {
        dbg.log_write(
            frame,
            &ch,
            "BP_Spawner",
            true,
            true,
            false,
            ETickingGroup::PrePhysics,
            Some(&gd),
            0,
        );
    }
    if dbg.frame_data.len() != 2
        || dbg.frame_data[0].frame_number != 11
        || dbg.frame_data[1].frame_number != 12
    {
        return Err("NDC debug capture ring buffer eviction mismatch".to_string());
    }
    if !dbg.output_log_lines[0].contains("(BP[X]/CPU[X]/GPU[ ])")
        || !dbg.output_log_lines[0].contains("\"Intensity\":2.5")
    {
        return Err(format!(
            "NDC debug log format mismatch: {}",
            dbg.output_log_lines[0]
        ));
    }
    let dump = dbg.dump_all_writes_to_log(12);
    if dump.len() < 5 {
        return Err("DumpAllWritesToLog produced too few lines".to_string());
    }
    Ok(())
}

/// Verify FNiagaraParameterBinding emitter/variable renames, removal reset, value safety, and inline 16B storage.
fn test_parameter_binding() -> Result<(), String> {
    let default_var = FNiagaraVariableBase {
        name: "Emitter.DefaultSpeed".to_string(),
        type_name: "Float".to_string(),
        ..Default::default()
    };
    let mut bind = param_bind::FNiagaraParameterBinding::default();
    bind.set_default_parameter(default_var.clone());
    bind.on_rename_emitter("Sparks");
    if bind.resolved_parameter.name != "Sparks.DefaultSpeed" || !bind.is_set_to_default() {
        return Err("ParameterBinding OnRenameEmitter mismatch".to_string());
    }

    let renamed = FNiagaraVariableBase {
        name: "Emitter.MaxSpeed".to_string(),
        type_name: "Float".to_string(),
        ..Default::default()
    };
    if !bind.on_rename_variable(&default_var, &renamed, "Sparks")
        || bind.resolved_parameter.name != "Sparks.MaxSpeed"
    {
        return Err("ParameterBinding OnRenameVariable mismatch".to_string());
    }
    if !bind.on_remove_variable(&renamed, "Sparks") || !bind.is_set_to_default() {
        return Err("ParameterBinding OnRemoveVariable did not restore default".to_string());
    }
    let desc = bind.to_binding_string(Some(&[0x0A, 0xFF]));
    if desc != "Type(Float) Name(Sparks.DefaultSpeed) Value(0AFF)" {
        return Err(format!("ParameterBinding ToString mismatch: {desc}"));
    }

    let mut with_val = param_bind::FNiagaraParameterBindingWithValue {
        binding: bind.clone(),
        default_value: vec![0u8; 4],
        expected_struct_size: 4,
    };
    if !with_val.set_constant_value(&[1, 2, 3, 4])
        || with_val.set_constant_value(&[1, 2])
        || with_val.get_constant_value() != Some(&[1, 2, 3, 4][..])
    {
        return Err("ParameterBindingWithValue size validation mismatch".to_string());
    }

    let mut inline = param_bind::FNiagaraParameterBindingWithInlineValue {
        binding: bind,
        ..Default::default()
    };
    inline.set_default_value_bytes(&[9, 8, 7, 6])?;
    if inline.get_default_value_bytes() != [9, 8, 7, 6]
        || inline.set_default_value_bytes(&[0u8; 20]).is_ok()
    {
        return Err("ParameterBindingWithInlineValue bounds check mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraSystemMemReport CLI parsing, Verbose script splits, editor-only filtering, and Basic pruning.
fn test_system_mem_report() -> Result<(), String> {
    let args =
        mem_report::FNiagaraSystemMemReport::parse_console_args(&["-filter=*Fire*", "-type=1"]);
    if args.wildcard_filter != "*Fire*"
        || args.report_type != mem_report::ENiagaraMemReportType::Verbose
    {
        return Err("MemReport CLI arg parsing mismatch".to_string());
    }

    let tree = mem_report::FNiagaraMemObjectSnapshot {
        object_name: "NS_Fire".to_string(),
        object_class: "NiagaraSystem".to_string(),
        kind: mem_report::EMemReportObjectKind::System,
        resource_size_bytes: 1000,
        needs_load_for_client: true,
        sub_objects: vec![
            mem_report::FNiagaraMemObjectSnapshot {
                object_name: "EditorGraph".to_string(),
                object_class: "NiagaraGraph".to_string(),
                is_editor_only: true,
                resource_size_bytes: 9999,
                ..Default::default()
            },
            mem_report::FNiagaraMemObjectSnapshot {
                object_name: "Flames".to_string(),
                object_class: "NiagaraEmitter".to_string(),
                kind: mem_report::EMemReportObjectKind::Emitter,
                resource_size_bytes: 500,
                needs_load_for_client: true,
                sub_objects: vec![
                    mem_report::FNiagaraMemObjectSnapshot {
                        object_name: "UpdateScript".to_string(),
                        object_class: "NiagaraScript".to_string(),
                        kind: mem_report::EMemReportObjectKind::Script,
                        resource_size_bytes: 400,
                        needs_load_for_client: true,
                        byte_code_bytes: 120,
                        rapid_iteration_bytes: 80,
                        exec_param_store_bytes: 50,
                        ..Default::default()
                    },
                    mem_report::FNiagaraMemObjectSnapshot {
                        object_name: "CurveDI".to_string(),
                        object_class: "NiagaraDataInterfaceCurve".to_string(),
                        kind: mem_report::EMemReportObjectKind::DataInterface,
                        resource_size_bytes: 200,
                        needs_load_for_client: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let mut report = mem_report::FNiagaraSystemMemReport::default();
    report.generate_report(mem_report::ENiagaraMemReportType::Verbose, &tree);
    let script_node = report
        .nodes
        .iter()
        .find(|n| n.object_name == "UpdateScript")
        .ok_or_else(|| "Missing UpdateScript node in Verbose report".to_string())?;
    if script_node.exclusive_size_bytes != 150
        || report.nodes[0].inclusive_size_bytes != 2100
        || report.data_interface_size_bytes != 200
    {
        return Err(format!("Verbose MemReport breakdown mismatch: {report:?}"));
    }

    report.generate_report(mem_report::ENiagaraMemReportType::Basic, &tree);
    if report.nodes.len() != 2 || report.nodes[0].inclusive_size_bytes != 2100 {
        return Err(format!(
            "Basic MemReport pruning mismatch: {:?}",
            report.nodes
        ));
    }
    Ok(())
}
