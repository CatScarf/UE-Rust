#[path = "niagara_world_and_buffers.rs"]
mod niagara_world_and_buffers;

use std::sync::Arc;
use std::thread;

use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_data_channel::{
    ETickingGroup, FNiagaraDataChannelNamedVariable, UNiagaraDataChannel,
};
use niagara::niagara_data_channel_read as dc_read;
use niagara::niagara_data_channel_variable::FNiagaraTypeDefinition;
use niagara::niagara_data_channel_write as dc_write;
use niagara::niagara_decal_renderer_properties::UNiagaraDecalRendererProperties;
use niagara::niagara_renderer_decals::{
    DECAL_CAPACITY_ALIGNMENT, FNiagaraRendererDecals, FSortOrderRange, align_decal_capacity,
    build_sort_order_ranges,
};
use niagara::niagara_type_registry as type_reg;

/// Port of UE 6 `NiagaraTypeRegistryTest.cpp` (RegisterResolve, TypeObjectQueries, StaleIndex, InvalidateRebind, SuspendUnmount, Concurrency).
fn test_type_registry_ue6_parity() -> Result<(), String> {
    let registry = Arc::new(type_reg::FNiagaraTypeRegistry::new());

    // 1. RegisterAndResolve + Core types
    let float_handle = registry.get_core_type_handle(type_reg::ENiagaraCoreType::Float);
    if !registry.resolve(float_handle).is_valid()
        || registry.resolve(float_handle).name != "NiagaraFloat"
    {
        return Err("Core Float type handle failed to resolve".to_string());
    }
    if registry
        .resolve(type_reg::FNiagaraTypeDefinitionHandle::default())
        .is_valid()
    {
        return Err("Default handle must resolve to an invalid type".to_string());
    }

    let enum_def = type_reg::FNiagaraRegisteredTypeDef::new(
        10_001,
        "/Temp/NiagaraTypeRegistryTest/RegisterResolve/",
        "RegisterAndResolve",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    let handle = registry.register(
        &enum_def,
        type_reg::FNiagaraTypeRegistryFlags::ALLOW_ANY_VARIABLE,
    );
    let resolved = registry.resolve(handle);
    if !resolved.is_valid() || resolved.object_id != 10_001 {
        return Err("Registered enum did not resolve to its own object".to_string());
    }
    let fresh_copy = type_reg::FNiagaraRegisteredTypeDef::new(
        10_001,
        "/Temp/NiagaraTypeRegistryTest/RegisterResolve/",
        "RegisterAndResolve",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    if registry.register(&enum_def, type_reg::FNiagaraTypeRegistryFlags::NONE) != handle
        || registry.register(&fresh_copy, type_reg::FNiagaraTypeRegistryFlags::NONE) != handle
        || !registry
            .get_registered_types()
            .iter()
            .any(|t| t.object_id == 10_001)
    {
        return Err("Re-registering same definition must return identical handle".to_string());
    }

    // 2. TypeObjectQueries (including unmounted type remaining discoverable for in-flight compiles)
    let reg_enum = type_reg::FNiagaraRegisteredTypeDef::new(
        10_002,
        "/Temp/NiagaraTypeRegistryTest/TypeObjectQueries/",
        "QueryRegistered",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    let _ = registry.register(&reg_enum, type_reg::FNiagaraTypeRegistryFlags::NONE);
    if registry.is_registered_type_object(0)
        || !registry.is_registered_type_object(10_002)
        || registry.is_registered_type_object(99_999)
    {
        return Err("TypeObjectQueries initial lookup failed".to_string());
    }
    registry.invalidate_types_by_path("/Temp/NiagaraTypeRegistryTest/TypeObjectQueries/");
    if !registry.is_registered_type_object(10_002)
        || !registry.any_registered_type_object(|t| {
            t.package_path == "/Temp/NiagaraTypeRegistryTest/TypeObjectQueries/"
        })
    {
        return Err("Unmounted type must still be found by TypeObjectQueries".to_string());
    }

    // 3. StaleCachedIndexIsIgnored
    let first_enum = type_reg::FNiagaraRegisteredTypeDef::new(
        10_003,
        "/Temp/NiagaraTypeRegistryTest/StaleIndex/",
        "StaleFirst",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    let second_enum = type_reg::FNiagaraRegisteredTypeDef::new(
        10_004,
        "/Temp/NiagaraTypeRegistryTest/StaleIndex/",
        "StaleSecond",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    let h1 = registry.register(&first_enum, type_reg::FNiagaraTypeRegistryFlags::NONE);
    let h2 = registry.register(&second_enum, type_reg::FNiagaraTypeRegistryFlags::NONE);
    let mut changed = (*registry.resolve(h1)).clone();
    changed.object_id = 10_004;
    changed.name = "StaleSecond".to_string();
    if registry.register(&changed, type_reg::FNiagaraTypeRegistryFlags::NONE) != h2
        || registry.resolve(h1).object_id != 10_003
    {
        return Err("Stale cached index was not safely ignored".to_string());
    }

    // 4. InvalidateAndRebind (preserves slot index and struct converter across unmount/recreate)
    let orig_rebind = type_reg::FNiagaraRegisteredTypeDef::new(
        10_005,
        "/Temp/NiagaraTypeRegistryTest/InvalidateRebind/",
        "Rebind",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    let rebind_handle = registry.register(&orig_rebind, type_reg::FNiagaraTypeRegistryFlags::NONE);
    let mut conv = type_reg::FNiagaraLwcStructConverter::default();
    conv.add_conversion_step(4, 0, 4, 0, type_reg::ENiagaraStructConversionType::CopyOnly);
    registry.register_struct_converter(rebind_handle, conv);

    let before_unmount = registry.resolve(rebind_handle);
    registry.invalidate_types_by_path("/Temp/NiagaraTypeRegistryTest/InvalidateRebind/");
    if registry.resolve(rebind_handle).object_id != 10_005
        || registry
            .get_registered_types()
            .iter()
            .any(|t| t.object_id == 10_005)
        || before_unmount.object_id != 10_005
        || !registry.get_struct_converter(rebind_handle).is_valid()
    {
        return Err("Invalidate unmount state mismatch".to_string());
    }

    let recreated = type_reg::FNiagaraRegisteredTypeDef::new(
        10_006,
        "/Temp/NiagaraTypeRegistryTest/InvalidateRebind/",
        "Rebind",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    let recreated_handle = registry.register(&recreated, type_reg::FNiagaraTypeRegistryFlags::NONE);
    if recreated_handle != rebind_handle
        || registry.resolve(rebind_handle).object_id != 10_006
        || !registry
            .get_registered_types()
            .iter()
            .any(|t| t.object_id == 10_006)
        || !registry.get_struct_converter(recreated_handle).is_valid()
    {
        return Err("Recreated type at same path failed to reclaim slot and converter".to_string());
    }

    // 5. SuspendedUnmountIsDeferred
    let susp_enum = type_reg::FNiagaraRegisteredTypeDef::new(
        10_007,
        "/Temp/NiagaraTypeRegistryTest/SuspendUnmount/",
        "Suspend",
        type_reg::ENiagaraUnderlyingType::Enum,
    );
    let susp_handle = registry.register(&susp_enum, type_reg::FNiagaraTypeRegistryFlags::NONE);
    {
        let _guard = registry.suspend_plugin_unmounting();
        registry.invalidate_types_by_path("/Temp/NiagaraTypeRegistryTest/SuspendUnmount/");
        if !registry
            .get_registered_types()
            .iter()
            .any(|t| t.object_id == 10_007)
        {
            return Err("Unmount during suspension must remain listed".to_string());
        }
    }
    if registry
        .get_registered_types()
        .iter()
        .any(|t| t.object_id == 10_007)
        || registry.resolve(susp_handle).object_id != 10_007
    {
        return Err(
            "Deferred unmount must apply on guard drop while keeping handle valid".to_string(),
        );
    }

    // 6. ConcurrentRegisterAndResolve across 8 threads
    let mut joins = Vec::new();
    for tid in 0..8u64 {
        let reg = Arc::clone(&registry);
        joins.push(thread::spawn(move || -> Result<(), String> {
            let mut seed = tid.wrapping_mul(2_654_435_761).wrapping_add(1);
            for _ in 0..500 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let idx = (seed % 64) as u32;
                let obj_id = 20_000 + u64::from(idx);
                let def = type_reg::FNiagaraRegisteredTypeDef::new(
                    obj_id,
                    "/Temp/NiagaraTypeRegistryTest/Concurrent/",
                    format!("Concurrent{idx}"),
                    type_reg::ENiagaraUnderlyingType::Enum,
                );
                let h = reg.register(&def, type_reg::FNiagaraTypeRegistryFlags::NONE);
                if reg.resolve(h).object_id != obj_id {
                    return Err("Concurrent type resolve mismatch".to_string());
                }
            }
            Ok(())
        }));
    }
    for j in joins {
        j.join()
            .map_err(|_| "Concurrent thread panicked".to_string())??;
    }
    Ok(())
}

/// Port of UE 6 `NiagaraDecalSortOrderRangesTest` + live `FNiagaraRendererDecals` primitive lifecycle.
fn test_decal_renderer_ue6_parity() -> Result<(), String> {
    let values = [-2, -2, 0, 3, 3, 3, 7, 9];
    let all_values = vec![
        FSortOrderRange {
            sort_order: -2,
            offset: 0,
            count: 2,
        },
        FSortOrderRange {
            sort_order: 0,
            offset: 2,
            count: 1,
        },
        FSortOrderRange {
            sort_order: 3,
            offset: 3,
            count: 3,
        },
        FSortOrderRange {
            sort_order: 7,
            offset: 6,
            count: 1,
        },
        FSortOrderRange {
            sort_order: 9,
            offset: 7,
            count: 1,
        },
    ];
    let capped_at_three = vec![
        FSortOrderRange {
            sort_order: -2,
            offset: 0,
            count: 2,
        },
        FSortOrderRange {
            sort_order: 0,
            offset: 2,
            count: 1,
        },
        FSortOrderRange {
            sort_order: 3,
            offset: 3,
            count: 5,
        },
    ];
    let one_range = vec![FSortOrderRange {
        sort_order: -2,
        offset: 0,
        count: 8,
    }];

    if !build_sort_order_ranges(&[], 16).is_empty()
        || build_sort_order_ranges(&values, 16) != all_values
        || build_sort_order_ranges(&values, 5) != all_values
        || build_sort_order_ranges(&values, 3) != capped_at_three
        || build_sort_order_ranges(&values, 1) != one_range
        || build_sort_order_ranges(&values, 0) != one_range
    {
        return Err("BuildSortOrderRanges parity mismatch".to_string());
    }
    if align_decal_capacity(1) != DECAL_CAPACITY_ALIGNMENT || align_decal_capacity(50) != 128 {
        return Err("align_decal_capacity mismatch".to_string());
    }

    // Live dataset -> decal renderer per-particle sort-order splitting + CPU rebasing
    let mut compiled = FNiagaraDataSetCompiledData::default();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Vector3f".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "DecalSortOrder".to_string(),
        type_name: "Int32".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.build_layout();
    let compiled_arc = Arc::new(compiled);

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::clone(&compiled_arc)), 3);
    ds.begin_simulate(false)?;
    ds.allocate(3, false)?;
    if let Some(dst) = ds.get_destination_data_mut() {
        dst.set_num_instances(3);
        let xs = [10.0f32, 20.0, 30.0];
        if let Some(px) = dst.get_float_component_mut(0) {
            for (slot, &x) in px.iter_mut().zip(xs.iter()) {
                *slot = x.to_bits();
            }
        }
        let orders = [5i32, 1, 5];
        if let Some(so) = dst.get_int32_component_mut(0) {
            for (slot, &o) in so.iter_mut().zip(orders.iter()) {
                *slot = o as u32;
            }
        }
    }
    ds.end_simulate(true)?;

    let mut props = UNiagaraDecalRendererProperties {
        material_path: "/Game/M_Decal".to_string(),
        decal_sort_order_binding: "DecalSortOrder".to_string(),
        ..Default::default()
    };
    props.cache_from_compiled_data(Some(&compiled_arc));
    if !props.b_sort_order_per_particle {
        return Err("Expected b_sort_order_per_particle to be true".to_string());
    }

    let mut renderer = FNiagaraRendererDecals::default();
    renderer.update_from_dataset(&props, &ds, true, [1000.0, 0.0, 0.0]);
    if renderer.get_num_decal_primitives() != 2 || renderer.get_decal_primitive_capacity() != 3 {
        return Err("Expected 2 sort-order primitives with total 3 decals".to_string());
    }
    if renderer.decal_primitives[0].settings.sort_order != 1
        || renderer.decal_primitives[1].settings.sort_order != 5
        || renderer.decal_primitives[1].cpu_instances.len() != 2
    {
        return Err("Decal primitive sort order grouping mismatch".to_string());
    }
    Ok(())
}

/// Verify end-to-end `UNiagaraDataInterfaceDataChannelWrite` -> `UNiagaraDataChannel` -> `UNiagaraDataInterfaceDataChannelRead`.
fn test_data_channel_read_write_di() -> Result<(), String> {
    let mut channel = UNiagaraDataChannel::new(
        505,
        "FootstepChannel",
        vec![
            FNiagaraDataChannelNamedVariable::new("Position", FNiagaraTypeDefinition::Vec3),
            FNiagaraDataChannelNamedVariable::new("Strength", FNiagaraTypeDefinition::Float),
        ],
    );
    channel.b_enforce_tick_group_read_write_order = true;
    channel.final_write_tick_group = ETickingGroup::EndPhysics;

    let mut game_data = channel.create_game_data();
    let writer = dc_write::UNiagaraDataInterfaceDataChannelWrite::new("FootstepChannel", 4);
    let mut write_inst = dc_write::FNDIDataChannelWriteInstanceData::default();
    writer.pre_simulate_tick(&mut write_inst, &channel);

    // Subtick suppression: non-final subtick writes are ignored when b_only_write_once_on_subticks=true
    if writer.append_entry(&mut write_inst, false).is_some() {
        return Err(
            "Writer must skip non-final subtick when b_only_write_once_on_subticks is true"
                .to_string(),
        );
    }
    let idx0 = writer
        .append_entry(&mut write_inst, true)
        .ok_or_else(|| "Append 0 failed".to_string())?;
    let idx1 = writer
        .append_entry(&mut write_inst, true)
        .ok_or_else(|| "Append 1 failed".to_string())?;
    writer.write_vector(&mut write_inst, "Position", idx0, [1.0, 2.0, 3.0]);
    writer.write_double(&mut write_inst, "Strength", idx0, 0.25);
    writer.write_vector(&mut write_inst, "Position", idx1, [4.0, 5.0, 6.0]);
    writer.write_double(&mut write_inst, "Strength", idx1, 0.9);
    writer.capture_sim_cache_frame(&mut write_inst, &channel);

    let published = writer.post_simulate_publish(&mut write_inst, &channel, &mut game_data);
    if published != 2 || write_inst.sim_cache_frames.len() != 1 {
        return Err("Writer publish or SimCache capture failed".to_string());
    }

    // Current-frame reader requires tick group after FinalWriteTickGroup
    let curr_reader = dc_read::UNiagaraDataInterfaceDataChannelRead::new("FootstepChannel", true);
    if curr_reader.calculate_tick_group(&channel) != ETickingGroup::PostPhysics {
        return Err("Current-frame reader tick group calculation mismatch".to_string());
    }

    // Advance frame so previous-frame reader observes all 2 published entries
    game_data.begin_frame(true);
    let prev_reader = dc_read::UNiagaraDataInterfaceDataChannelRead::new("FootstepChannel", false);
    let mut read_inst = dc_read::FNDIDataChannelReadInstanceData::default();
    if prev_reader.num(&game_data) != 2
        || prev_reader.read_vector(&game_data, "Position", 1) != Some([4.0, 5.0, 6.0])
    {
        return Err("Previous-frame reader failed to read published entries".to_string());
    }

    // Conditional spawn: only entry 1 has Strength > 0.5 -> spawn 4 particles, then scale by 0.5 -> 2 particles
    prev_reader.spawn_conditional(
        &mut read_inst,
        &game_data,
        dc_read::FNDIDataChannelSpawnCondition {
            variable: "Strength",
            op: dc_read::ENDIDataChannelSpawnConditionOp::Greater,
            threshold: 0.5,
        },
        4,
        dc_read::ENDIDataChannelSpawnMode::Override,
    );
    prev_reader.scale_spawn_count(
        &mut read_inst,
        0.5,
        dc_read::ENDIDataChannelSpawnScaleMode::Scale,
    );
    if read_inst.total_spawn_count() != 2 {
        return Err(format!(
            "Expected 2 scaled conditional spawns, got {}",
            read_inst.total_spawn_count()
        ));
    }
    let spawn_info = read_inst
        .get_ndc_spawn_info(1)
        .ok_or_else(|| "Missing NDC spawn info for particle 1".to_string())?;
    if spawn_info.ndc_index != 1 || spawn_info.exec_index_within_ndc != 1 {
        return Err("NDC spawn info mapping mismatch".to_string());
    }
    let consumed = prev_reader.consume_double(&mut read_inst, &game_data, "Strength");
    if consumed != Some((0, 0.25)) {
        return Err("DataChannel consume_double mismatch".to_string());
    }
    Ok(())
}

/// Run all Batch 12 Niagara TypeRegistry, DecalRenderer, and DataChannel Read/Write DI tests.
pub fn run() -> Result<(), String> {
    test_type_registry_ue6_parity()?;
    test_decal_renderer_ue6_parity()?;
    test_data_channel_read_write_di()?;
    niagara_world_and_buffers::run()?;
    Ok(())
}
