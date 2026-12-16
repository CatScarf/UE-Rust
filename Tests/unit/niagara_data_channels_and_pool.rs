#[path = "niagara_type_registry_and_decals.rs"]
mod niagara_type_registry_and_decals;

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_component_pool::{
    ENCPoolMethod, ENiagaraPoolWorldType, FNiagaraSystemPoolConfig, FNiagaraSystemTemplateId,
    UNiagaraComponentPool,
};
use niagara::niagara_data_channel::{
    ENiagaraResourceAccess, ETickingGroup, FNiagaraDataChannelNamedVariable,
    INiagaraDataChannelHandler, UNiagaraDataChannel,
};
use niagara::niagara_data_channel_manager::{FNiagaraDataChannelManager, FNiagaraReceiverId};
use niagara::niagara_data_channel_map as ndc_map;
use niagara::niagara_data_channel_variable::FNiagaraTypeDefinition;
use niagara::niagara_sim_cache::{
    FNiagaraSimCacheCreateParameters, FSimCacheTransform, UNiagaraSimCache,
};

/// Compute a stable hash value for any `Hash` key.
fn key_hash<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Helper building a map key prefixed with `42u32` matching UE `NiagaraDataChannelMapKeyTests`.
fn make_key_with_object(obj: Option<ndc_map::FObjectKey>) -> ndc_map::FNDCMapKey {
    let mut key = ndc_map::FNDCMapKey::new();
    let mut writer = ndc_map::FNDCMapKeyWriter::new(&mut key);
    writer.write_u32(42);
    writer.write_optional_object(obj);
    key
}

/// Helper building a map key prefixed with `42u32` and a numbered name.
fn make_key_with_name(name: ndc_map::FNDCName) -> ndc_map::FNDCMapKey {
    let mut key = ndc_map::FNDCMapKey::new();
    let mut writer = ndc_map::FNDCMapKeyWriter::new(&mut key);
    writer.write_u32(42);
    writer.write_name(name);
    key
}

/// Port of UE 6 `NiagaraDataChannelMapKeyTests.cpp` (all 5 automation tests).
fn test_data_channel_map_key_parity() -> Result<(), String> {
    let mut registry = ndc_map::FNDCObjectRegistry::new();

    // 1. ObjectInputsRouteIdentically
    let (sys_handle, sys_key) = registry.new_object(
        ndc_map::FObjectKey::null(),
        ndc_map::FNDCName::new("System", 0),
    );
    let expected = make_key_with_object(Some(sys_key));
    let mut entries: HashMap<ndc_map::FNDCMapKey, i32> = HashMap::new();
    entries.insert(expected.clone(), 17);

    let equivalent_keys = [
        make_key_with_object(Some(sys_key)),
        make_key_with_object(Some(ndc_map::FObjectKey::from_slot_key(sys_handle))),
    ];
    for key in &equivalent_keys {
        if entries.get(key) != Some(&17) {
            return Err("Equivalent object key did not reuse entry".to_string());
        }
        if key_hash(key) != key_hash(&expected) {
            return Err("Equal object keys must produce equal hashes".to_string());
        }
    }

    let null_key = make_key_with_object(None);
    entries.insert(null_key.clone(), 23);
    let explicit_null = make_key_with_object(Some(ndc_map::FObjectKey::null()));
    if entries.get(&explicit_null) != Some(&23) || null_key == expected {
        return Err("Null object key routing parity failed".to_string());
    }
    registry.mark_as_garbage(sys_handle);

    // 2. SameNamedObjectsRouteSeparately + object order sensitivity
    let (_, outer_a) = registry.new_object(
        ndc_map::FObjectKey::null(),
        ndc_map::FNDCName::new("OuterA", 0),
    );
    let (_, outer_b) = registry.new_object(
        ndc_map::FObjectKey::null(),
        ndc_map::FNDCName::new("OuterB", 0),
    );
    let (h_a, obj_a) = registry.new_object(outer_a, ndc_map::FNDCName::new("Handler", 0));
    let (h_b, obj_b) = registry.new_object(outer_b, ndc_map::FNDCName::new("Handler", 0));
    if registry.get_name(h_a) != registry.get_name(h_b) {
        return Err("Same-named objects fixture must share identical FName".to_string());
    }
    let key_a = make_key_with_object(Some(obj_a));
    let key_b = make_key_with_object(Some(obj_b));
    let mut id_entries: HashMap<ndc_map::FNDCMapKey, i32> = HashMap::new();
    id_entries.insert(key_a.clone(), 11);
    id_entries.insert(key_b.clone(), 22);
    if id_entries.len() != 2
        || id_entries.get(&key_a) != Some(&11)
        || id_entries.get(&key_b) != Some(&22)
    {
        return Err("Same-named objects must occupy separate map entries".to_string());
    }

    let mut fwd_key = ndc_map::FNDCMapKey::new();
    {
        let mut w = ndc_map::FNDCMapKeyWriter::new(&mut fwd_key);
        w.write_object_key(obj_a);
        w.write_object_key(obj_b);
    }
    let mut rev_key = ndc_map::FNDCMapKey::new();
    {
        let mut w = ndc_map::FNDCMapKeyWriter::new(&mut rev_key);
        w.write_object_key(obj_b);
        w.write_object_key(obj_a);
    }
    id_entries.insert(fwd_key.clone(), 33);
    id_entries.insert(rev_key.clone(), 44);
    if id_entries.get(&fwd_key) != Some(&33) || id_entries.get(&rev_key) != Some(&44) {
        return Err("Reversing object order must route to separate entry".to_string());
    }

    // 3. NumberedNamesRouteSeparately
    let name_a = ndc_map::FNDCName::new("Routing", 1);
    let name_b = ndc_map::FNDCName::new("Routing", 2);
    if name_a.comparison_index != name_b.comparison_index {
        return Err("Numbered names must share the same comparison index".to_string());
    }
    let mut name_entries: HashMap<ndc_map::FNDCMapKey, i32> = HashMap::new();
    name_entries.insert(make_key_with_name(name_a), 11);
    name_entries.insert(make_key_with_name(name_b), 22);
    if name_entries.len() != 2
        || name_entries.get(&make_key_with_name(name_a)) != Some(&11)
        || name_entries.get(&make_key_with_name(name_b)) != Some(&22)
    {
        return Err("Numbered names must route separately".to_string());
    }

    // 4. ImplicitObjectConvertersRemainPOD
    let mut pod_key = ndc_map::FNDCMapKey::new();
    {
        let mut w = ndc_map::FNDCMapKeyWriter::new(&mut pod_key);
        w.write_u32(42);
        w.write_pod_bytes(&123u32.to_le_bytes());
    }
    let mut scalar_key = ndc_map::FNDCMapKey::new();
    {
        let mut w = ndc_map::FNDCMapKeyWriter::new(&mut scalar_key);
        w.write_u32(42);
        w.write_u32(123);
    }
    if pod_key != scalar_key {
        return Err("POD payload must match raw scalar bytes".to_string());
    }
    let other_value: u32 = 456;
    let mut ptr_key = ndc_map::FNDCMapKey::new();
    {
        let mut w = ndc_map::FNDCMapKeyWriter::new(&mut ptr_key);
        w.write_u32(42);
        w.write_pod_pointer_addr((&other_value as *const u32) as usize);
    }
    if !ptr_key.key_objects.is_empty()
        || ptr_key.key_data.len() != std::mem::size_of::<u32>() + std::mem::size_of::<usize>()
    {
        return Err("Unrelated pointer must remain on the POD byte path".to_string());
    }

    // 5. ObjectCollectionDoesNotReuseEntry
    let gc_name = ndc_map::FNDCName::new("NDCMapKeyGCObject", 0);
    let (orig_handle, orig_obj) = registry.new_object(ndc_map::FObjectKey::null(), gc_name);
    let orig_key = make_key_with_object(Some(orig_obj));
    let mut gc_entries: HashMap<ndc_map::FNDCMapKey, i32> = HashMap::new();
    gc_entries.insert(orig_key.clone(), 11);
    registry.mark_as_garbage(orig_handle);
    registry.collect_garbage();
    if registry.is_valid(orig_handle) {
        return Err("Garbage-collected object handle must not remain valid".to_string());
    }
    let (_, repl_obj) = registry.new_object(ndc_map::FObjectKey::null(), gc_name);
    let repl_key = make_key_with_object(Some(repl_obj));
    if repl_key == orig_key || gc_entries.contains_key(&repl_key) {
        return Err("Replacement object after GC must not collide with retired key".to_string());
    }
    gc_entries.insert(repl_key.clone(), 22);
    if gc_entries.get(&orig_key) != Some(&11) || gc_entries.get(&repl_key) != Some(&22) {
        return Err("Stored original key and replacement key must both stay distinct".to_string());
    }
    Ok(())
}

/// Verify `UNiagaraDataChannel`, `UNiagaraDataChannelHandlerMapBase`, and `FNiagaraDataChannelManager`.
fn test_data_channel_manager_and_map_handler() -> Result<(), String> {
    let mut channel = UNiagaraDataChannel::new(
        101,
        "ImpactChannel",
        vec![
            FNiagaraDataChannelNamedVariable::new("Position", FNiagaraTypeDefinition::Vec3),
            FNiagaraDataChannelNamedVariable::new("Intensity", FNiagaraTypeDefinition::Float),
        ],
    );
    channel.b_enforce_tick_group_read_write_order = true;
    channel.final_write_tick_group = ETickingGroup::EndPhysics;
    if !channel.is_valid()
        || !channel.can_write_in_tick_group(ETickingGroup::DuringPhysics)
        || channel.can_write_in_tick_group(ETickingGroup::PostPhysics)
        || channel.can_read_current_frame_in_tick_group(ETickingGroup::EndPhysics)
        || !channel.can_read_current_frame_in_tick_group(ETickingGroup::PostPhysics)
    {
        return Err("DataChannel tick-group ordering enforcement failed".to_string());
    }

    let channel_arc = Arc::new(channel);
    let mut mgr = FNiagaraDataChannelManager::new();
    let handler = mgr
        .find_or_lazy_init_handler(Arc::clone(&channel_arc))
        .ok_or_else(|| "Lazy handler init failed".to_string())?;
    {
        let data = handler
            .game_data_mut()
            .ok_or_else(|| "Global handler missing game data".to_string())?;
        let idx = data.append_elements(2);
        if idx != 0
            || !data.write_vector("Position", 0, [10.0, 20.0, 30.0])
            || !data.write_double("Intensity", 0, 0.75)
        {
            return Err("Failed writing to DataChannel game data".to_string());
        }
    }

    mgr.begin_frame(0.016);
    {
        let h = mgr
            .find_data_channel_handler(channel_arc.id)
            .ok_or_else(|| "Handler disappeared after begin_frame".to_string())?;
        let data = h
            .game_data()
            .ok_or_else(|| "Missing game data after begin_frame".to_string())?;
        if data.num() != 0
            || data.prev_num() != 2
            || data.read_vector("Position", 0, true) != Some([10.0, 20.0, 30.0])
            || data.read_double("Intensity", 0, true) != Some(0.75)
        {
            return Err("Previous frame swap failed in DataChannel game data".to_string());
        }
    }

    // Deferred receiver restarts flush after tick handlers execute
    mgr.queue_receiver_restart(FNiagaraReceiverId(7));
    mgr.queue_receiver_restart(FNiagaraReceiverId(7)); // deduplicated
    mgr.queue_receiver_restart(FNiagaraReceiverId(9));
    let mut restarted = Vec::new();
    mgr.tick(0.016, ETickingGroup::PostPhysics, |id| {
        restarted.push(id);
        true
    });
    if restarted != vec![FNiagaraReceiverId(7), FNiagaraReceiverId(9)]
        || mgr.restarted_receivers().len() != 2
    {
        return Err("Deferred receiver restarts failed".to_string());
    }

    // Map handler routing + idle entry reclamation into free pool
    let mut map_handler = ndc_map::UNiagaraDataChannelHandlerMapBase::new(Some(
        ndc_map::FObjectKey::from_parts(1, 1),
    ));
    map_handler.set_entry_idle_timeout(1.0);
    map_handler.init(Arc::clone(&channel_arc));

    let mut ctx_a = ndc_map::FNDCAccessContextMapBase {
        routing_tag: 1,
        routing_name: Some(ndc_map::FNDCName::new("Zone", 1)),
        ..Default::default()
    };
    let mut ctx_b = ndc_map::FNDCAccessContextMapBase {
        routing_tag: 1,
        routing_name: Some(ndc_map::FNDCName::new("Zone", 2)),
        ..Default::default()
    };
    if map_handler
        .find_or_add_entry(&mut ctx_a, ENiagaraResourceAccess::ReadOnly)
        .is_some()
    {
        return Err("ReadOnly access must not lazily allocate map entry".to_string());
    }
    let e_a = map_handler
        .find_or_add_entry(&mut ctx_a, ENiagaraResourceAccess::WriteOnly)
        .ok_or_else(|| "WriteOnly access failed to create entry A".to_string())?;
    let e_b = map_handler
        .find_or_add_entry(&mut ctx_b, ENiagaraResourceAccess::WriteOnly)
        .ok_or_else(|| "WriteOnly access failed to create entry B".to_string())?;
    if e_a == e_b || map_handler.active_entry_count() != 2 || ctx_a.spawned_systems.len() != 1 {
        return Err("Map handler entry separation or spawn tracking failed".to_string());
    }
    if map_handler.find_entry_for_spawned_component(ctx_a.spawned_systems[0]) != Some(e_a) {
        return Err("Spawned component reverse lookup failed".to_string());
    }
    // Detach spawned components on entry B and let it expire to free pool
    if let Some(entry_b) = map_handler.get_entry_mut(e_b) {
        entry_b.spawned_components.clear();
    }
    map_handler.begin_frame(1.5);
    if map_handler.active_entry_count() != 1 || map_handler.free_entry_count() != 1 {
        return Err("Idle map entry was not recycled to free pool".to_string());
    }
    mgr.cleanup();
    Ok(())
}

/// Port of UE 6 `NiagaraComponentPoolTests.cpp` specs (reuse, reset, disabled, MaxPoolSize, ClearPool, Remove, Cleanup, Priming).
fn test_component_pool_ue6_parity() -> Result<(), String> {
    let sys_a = FNiagaraSystemPoolConfig {
        template_id: FNiagaraSystemTemplateId(1),
        max_pool_size: 2,
        pool_prime_size: 0,
        b_fully_loaded: true,
    };
    let sys_b = FNiagaraSystemPoolConfig {
        template_id: FNiagaraSystemTemplateId(2),
        max_pool_size: 2,
        pool_prime_size: 0,
        b_fully_loaded: true,
    };

    // Reuse & template isolation
    let mut pool = UNiagaraComponentPool::new(ENiagaraPoolWorldType::Game);
    let first = pool.create_world_particle_system(sys_a, ENCPoolMethod::ManualRelease, 1.0);
    if pool.get_component(first).map(|c| c.pooling_method) != Some(ENCPoolMethod::ManualRelease) {
        return Err("New pooled component must carry caller's pooling method".to_string());
    }
    pool.reclaim_world_particle_system(first, 1.0);
    if pool.get_component(first).map(|c| c.pooling_method) != Some(ENCPoolMethod::FreeInPool)
        || pool.count_free_in_pool(sys_a.template_id) != 1
    {
        return Err("Reclaimed component must be free in pool".to_string());
    }
    let other = pool.create_world_particle_system(sys_b, ENCPoolMethod::ManualRelease, 1.0);
    let second = pool.create_world_particle_system(sys_a, ENCPoolMethod::ManualRelease, 1.0);
    if other == first || second != first || pool.count_free_in_pool(sys_a.template_id) != 0 {
        return Err("Pool template isolation or reuse failed".to_string());
    }

    // State reset on reclaim (transform, attachment, shadow, cull distance, visibility)
    if let Some(c) = pool.get_component_mut(second) {
        c.attach_parent = Some(999);
        c.relative_scale_3d = [3.0, 4.0, 5.0];
        c.b_absolute_location = true;
        c.b_absolute_rotation = true;
        c.b_absolute_scale = true;
        c.b_cast_shadow = true;
        c.ld_max_draw_distance = 500.0;
        c.b_visible = true;
    }
    pool.reclaim_world_particle_system(second, 2.0);
    let reclaimed = pool
        .get_component(second)
        .ok_or_else(|| "Reclaimed component missing".to_string())?;
    if reclaimed.attach_parent.is_some()
        || reclaimed.relative_scale_3d != [1.0, 1.0, 1.0]
        || reclaimed.b_absolute_location
        || reclaimed.b_absolute_rotation
        || reclaimed.b_absolute_scale
        || reclaimed.b_cast_shadow
        || reclaimed.ld_max_draw_distance != f32::MAX
        || reclaimed.b_visible
    {
        return Err("Reclaim failed to reset leaked component state".to_string());
    }
    let reused = pool.create_world_particle_system(sys_a, ENCPoolMethod::ManualRelease, 2.0);
    if reused != second || !pool.get_component(reused).is_some_and(|c| c.b_visible) {
        return Err("Reused component must be visible again".to_string());
    }

    // MaxPoolSize overflow destroys excess release
    let mut overflow_pool = UNiagaraComponentPool::new(ENiagaraPoolWorldType::Game);
    let mut keys = Vec::new();
    for _ in 0..3 {
        keys.push(overflow_pool.create_world_particle_system(
            sys_a,
            ENCPoolMethod::ManualRelease,
            1.0,
        ));
    }
    let unique: HashSet<_> = keys.iter().copied().collect();
    if unique.len() != 3 {
        return Err("Expected 3 distinct components".to_string());
    }
    for &k in &keys {
        overflow_pool.reclaim_world_particle_system(k, 1.0);
    }
    let destroyed_count = keys
        .iter()
        .filter(|&&k| {
            overflow_pool
                .get_component(k)
                .is_some_and(|c| c.is_destroyed())
        })
        .count();
    if overflow_pool.count_free_in_pool(sys_a.template_id) != 2 || destroyed_count != 1 {
        return Err("MaxPoolSize overflow must destroy exactly 1 excess component".to_string());
    }

    // Disabled pooling destroys on release and never reuses
    let mut disabled_pool = UNiagaraComponentPool::new(ENiagaraPoolWorldType::Game);
    disabled_pool.b_enabled = false;
    let d1 = disabled_pool.create_world_particle_system(sys_a, ENCPoolMethod::ManualRelease, 1.0);
    disabled_pool.reclaim_world_particle_system(d1, 1.0);
    if !disabled_pool
        .get_component(d1)
        .is_some_and(|c| c.is_destroyed())
        || disabled_pool.count_free_in_pool(sys_a.template_id) != 0
    {
        return Err("Disabled pool must destroy released component".to_string());
    }

    // ClearPool & RemoveComponentsBySystem isolate templates
    let mut clear_pool = UNiagaraComponentPool::new(ENiagaraPoolWorldType::Game);
    let ca = clear_pool.create_world_particle_system(sys_a, ENCPoolMethod::ManualRelease, 1.0);
    let cb = clear_pool.create_world_particle_system(sys_b, ENCPoolMethod::ManualRelease, 1.0);
    clear_pool.reclaim_world_particle_system(ca, 1.0);
    clear_pool.reclaim_world_particle_system(cb, 1.0);
    clear_pool.clear_pool(sys_a.template_id);
    if !clear_pool
        .get_component(ca)
        .is_some_and(|c| c.is_destroyed())
        || clear_pool
            .get_component(cb)
            .is_some_and(|c| c.is_destroyed())
    {
        return Err("ClearPool must destroy only the targeted template".to_string());
    }
    clear_pool.remove_components_by_system(sys_b.template_id);
    if !clear_pool
        .get_component(cb)
        .is_some_and(|c| c.is_destroyed())
    {
        return Err("RemoveComponentsBySystem must destroy target template".to_string());
    }

    // Idempotent Cleanup destroys free and in-use components
    let in_use = clear_pool.create_world_particle_system(sys_a, ENCPoolMethod::ManualRelease, 1.0);
    clear_pool.cleanup(true);
    clear_pool.cleanup(true);
    if !clear_pool
        .get_component(in_use)
        .is_some_and(|c| c.is_destroyed())
    {
        return Err("Cleanup must destroy in-use pooled components".to_string());
    }

    // PrimePool: min(PoolPrimeSize, MaxPoolSize) in game worlds only, preserved across KillUnusedComponents
    let primed_cfg = FNiagaraSystemPoolConfig {
        template_id: FNiagaraSystemTemplateId(99),
        max_pool_size: 2,
        pool_prime_size: 3,
        b_fully_loaded: true,
    };
    let mut game_pool = UNiagaraComponentPool::new(ENiagaraPoolWorldType::Game);
    game_pool.prime_pool(primed_cfg, 0.0);
    game_pool.prime_pool(primed_cfg, 0.0);
    if game_pool.count_free_in_pool(primed_cfg.template_id) != 2 {
        return Err("PrimePool must pre-create min(PoolPrimeSize, MaxPoolSize)".to_string());
    }
    game_pool.periodic_cleanup(1000.0);
    if game_pool.count_free_in_pool(primed_cfg.template_id) != 2 {
        return Err("KillUnusedComponents must not evict below PoolPrimeSize".to_string());
    }
    let mut preview_pool = UNiagaraComponentPool::new(ENiagaraPoolWorldType::EditorPreview);
    preview_pool.prime_pool(primed_cfg, 0.0);
    if preview_pool.count_free_in_pool(primed_cfg.template_id) != 0 {
        return Err("Non-game world must not prime pool".to_string());
    }
    Ok(())
}

/// Verify `UNiagaraSimCache` capture, interpolation, transform rebasing, and binary serialization.
fn test_sim_cache_capture_playback_and_serialize() -> Result<(), String> {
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
        name: "UniqueID".to_string(),
        type_name: "Int32".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.build_layout();
    let compiled_arc = Arc::new(compiled);

    let mut src_ds = FNiagaraDataSet::new();
    src_ds.init(Some(Arc::clone(&compiled_arc)), 2);

    let params = FNiagaraSimCacheCreateParameters {
        b_allow_interpolation: true,
        b_allow_rebasing: true,
        ..Default::default()
    };

    let mut cache = UNiagaraSimCache::default();
    cache.begin_write(
        "SmokeSystem",
        params,
        None,
        &[("SmokeEmitter", &compiled_arc, false)],
    );

    // Frame 0: positions (0, 0, 0) and (10, 0, 0)
    write_test_particles(
        &mut src_ds,
        &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        &[100, 101],
    )?;
    cache.write_frame(
        0.0,
        0,
        FSimCacheTransform {
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
        &[&src_ds],
    )?;

    // Frame 1: positions (4, 8, 12) and (20, 4, 0)
    write_test_particles(
        &mut src_ds,
        &[[4.0, 8.0, 12.0], [20.0, 4.0, 0.0]],
        &[100, 101],
    )?;
    cache.write_frame(
        0.5,
        1,
        FSimCacheTransform {
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
        &[&src_ds],
    )?;

    // Binary round-trip
    let blob = cache.serialize_to_bytes();
    let restored = UNiagaraSimCache::deserialize_from_bytes(&blob)?;
    if restored.get_num_frames() != 2 || restored.get_num_emitters() != 1 {
        return Err("SimCache deserialization frame/emitter count mismatch".to_string());
    }

    // Playback at frame 0.5 with +100 X rebasing offset
    let mut playback_ds = FNiagaraDataSet::new();
    playback_ds.init(Some(Arc::clone(&compiled_arc)), 2);
    let count = restored.read_emitter_frame_into_dataset(
        0,
        0.5,
        FSimCacheTransform {
            translation: [100.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
        &mut playback_ds,
    )?;
    if count != 2 {
        return Err(format!("Expected 2 replayed instances, got {count}"));
    }
    let buf = playback_ds
        .get_current_data()
        .ok_or_else(|| "Playback dataset missing current buffer".to_string())?;
    let x0 = f32::from_bits(buf.get_float_component(0).map_or(0, |p| p[0]));
    let y0 = f32::from_bits(buf.get_float_component(1).map_or(0, |p| p[0]));
    let z0 = f32::from_bits(buf.get_float_component(2).map_or(0, |p| p[0]));
    let x1 = f32::from_bits(buf.get_float_component(0).map_or(0, |p| p[1]));
    let id1 = buf.get_int32_component(0).map_or(0, |p| p[1]) as i32;
    if (x0 - 102.0).abs() > 1e-4
        || (y0 - 4.0).abs() > 1e-4
        || (z0 - 6.0).abs() > 1e-4
        || (x1 - 115.0).abs() > 1e-4
        || id1 != 101
    {
        return Err(format!(
            "SimCache interpolation/rebase mismatch: p0=({x0},{y0},{z0}) x1={x1} id1={id1}"
        ));
    }
    Ok(())
}

/// Populate a two-variable test dataset with positions and unique IDs.
fn write_test_particles(
    ds: &mut FNiagaraDataSet,
    positions: &[[f32; 3]],
    ids: &[i32],
) -> Result<(), String> {
    ds.begin_simulate(false)?;
    ds.allocate(positions.len() as i32, false)?;
    if let Some(dst) = ds.get_destination_data_mut() {
        dst.set_num_instances(positions.len() as u32);
        for axis in 0..3 {
            if let Some(plane) = dst.get_float_component_mut(axis) {
                for (slot, pos) in plane.iter_mut().zip(positions.iter()) {
                    *slot = pos[axis].to_bits();
                }
            }
        }
        if let Some(plane) = dst.get_int32_component_mut(0) {
            for (slot, &id) in plane.iter_mut().zip(ids.iter()) {
                *slot = id as u32;
            }
        }
    }
    ds.end_simulate(true)
}

/// Run all Batch 11 Niagara DataChannel, ComponentPool, and SimCache tests.
pub fn run() -> Result<(), String> {
    test_data_channel_map_key_parity()?;
    test_data_channel_manager_and_map_handler()?;
    test_component_pool_ue6_parity()?;
    test_sim_cache_capture_playback_and_serialize()?;
    niagara_type_registry_and_decals::run()?;
    Ok(())
}
