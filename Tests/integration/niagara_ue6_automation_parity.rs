#[path = "niagara_ue6_runtime_parity.rs"]
mod niagara_ue6_runtime_parity;
use niagara::compiled_data::{
    ENiagaraSimTarget, FNiagaraDataSetCompiledData, FNiagaraVariableBase,
    FNiagaraVariableLayoutInfo,
};
use niagara::data_set_accessor::{load_half, store_half};
use niagara::dataset::{FNiagaraDataBuffer, FNiagaraDataSet};
use niagara::niagara_component_pool::ENiagaraPoolWorldType;
use niagara::niagara_data_channel::{
    ENiagaraResourceAccess, FNiagaraDataChannelNamedVariable, UNiagaraDataChannel,
};
use niagara::niagara_data_channel_islands::{
    ENiagaraDataChannelIslandMode, UNiagaraDataChannelHandlerIslands, UNiagaraDataChannelIslands,
};
use niagara::niagara_data_channel_variable::FNiagaraTypeDefinition;
use niagara::niagara_effect_type as effect_type;
use niagara::niagara_gpu_instance_count_manager::{
    ENiagaraGPUCountUpdatePhase, ENiagaraGpuComputeTickStage, FDrawIndirectArgs,
    FNiagaraDrawIndirectArgGenTaskInfo, FNiagaraGPUInstanceCountManager,
};
use niagara::niagara_world_manager::{FNiagaraCachedViewInfo, FNiagaraWorldManager};
use std::collections::HashSet;
use std::sync::Arc;

const NUM_FLOAT_COMPS: usize = 7;
const NUM_INT_COMPS: usize = 2;
const NUM_HALF_COMPS: usize = 2;

/// Execute official UE 6 Niagara runtime automation test contracts against our Rust runtime.
pub fn run() -> Result<(), String> {
    gpu_instance_count_acquire_init_free_reuse()?;
    gpu_instance_count_draw_indirect_args()?;
    data_set_cpu_storage_contracts()?;
    data_channel_islands_routing_contracts()?;
    scalability_lod_distance_and_pre_cull_contracts()?;
    niagara_ue6_runtime_parity::run()?;
    Ok(())
}

/// Port of UE 6 `Niagara.Runtime.Gpu.InstanceCounts.AcquireInitFreeReuse`.
fn gpu_instance_count_acquire_init_free_reuse() -> Result<(), String> {
    const NUM_SLOTS: usize = 6;
    const FREED_INDICES: [usize; 2] = [1, 4];

    let mut mgr = FNiagaraGPUInstanceCountManager::new();
    mgr.resize_buffers(NUM_SLOTS);

    let mut acquired = Vec::with_capacity(NUM_SLOTS);
    let mut init_values = Vec::with_capacity(NUM_SLOTS);
    let mut unique = HashSet::new();
    for idx in 0..NUM_SLOTS {
        let slot = mgr.acquire_entry();
        if slot == u32::MAX || !unique.insert(slot) {
            return Err(format!(
                "AcquireEntry returned invalid or duplicate slot {slot}"
            ));
        }
        let val = 100u32 + 7u32 * (idx as u32);
        mgr.add_instance_count_init_task(slot, val);
        acquired.push(slot);
        init_values.push(val);
    }

    mgr.process_init_instance_count_tasks();
    for idx in 0..NUM_SLOTS {
        if mgr.get_count(acquired[idx]) != init_values[idx] {
            return Err(format!(
                "Init task mismatch on slot {}: got {}, expected {}",
                acquired[idx],
                mgr.get_count(acquired[idx]),
                init_values[idx]
            ));
        }
    }

    // Free one via FreeEntry (verifying caller offset reset to u32::MAX) and one via FreeEntryArray.
    let mut freed0 = acquired[FREED_INDICES[0]];
    mgr.free_entry(&mut freed0);
    if freed0 != u32::MAX {
        return Err("FreeEntry did not reset caller offset to INDEX_NONE".to_string());
    }
    mgr.free_entry_array(&[acquired[FREED_INDICES[1]]]);
    if !mgr.has_entries_pending_free() {
        return Err("Freed entries must stay pending until PreOpaque update".to_string());
    }

    // Acquiring before PreOpaque must NOT hand out pending-free slots.
    for _ in 0..FREED_INDICES.len() {
        let s = mgr.acquire_entry();
        if s == acquired[FREED_INDICES[0]] || s == acquired[FREED_INDICES[1]] || !unique.insert(s) {
            return Err(format!(
                "Pre-update acquisition returned pending-free or live slot {s}"
            ));
        }
    }

    // Live slots also get draw-indirect tasks before PreOpaque.
    for (idx, &slot) in acquired.iter().enumerate() {
        if !FREED_INDICES.contains(&idx) {
            mgr.add_draw_indirect(
                FNiagaraDrawIndirectArgGenTaskInfo::new(slot, 6, 0, false, false),
                ENiagaraGpuComputeTickStage::PreInitViews,
            );
        }
    }

    mgr.update_draw_indirect_buffers(ENiagaraGPUCountUpdatePhase::PreOpaque);
    if mgr.has_entries_pending_free() {
        return Err("PreOpaque update must consume all pending frees".to_string());
    }

    for idx in 0..NUM_SLOTS {
        let is_freed = FREED_INDICES.contains(&idx);
        let expected = if is_freed { 0 } else { init_values[idx] };
        if mgr.get_count(acquired[idx]) != expected {
            return Err(format!(
                "Post-PreOpaque count mismatch at slot {}: got {}, expected {}",
                acquired[idx],
                mgr.get_count(acquired[idx]),
                expected
            ));
        }
    }

    mgr.update_draw_indirect_buffers(ENiagaraGPUCountUpdatePhase::PostOpaque);

    let expected_reuse: HashSet<u32> = [acquired[FREED_INDICES[0]], acquired[FREED_INDICES[1]]]
        .into_iter()
        .collect();
    let mut actual_reuse = HashSet::new();
    for _ in 0..FREED_INDICES.len() {
        actual_reuse.insert(mgr.acquire_entry());
    }
    if actual_reuse != expected_reuse {
        return Err(format!(
            "Freed slots were not reused after update: got {actual_reuse:?}, expected {expected_reuse:?}"
        ));
    }
    let next_slot = mgr.acquire_entry();
    if next_slot == u32::MAX || unique.contains(&next_slot) {
        return Err(format!(
            "Post-reuse acquisition returned invalid or live slot {next_slot}"
        ));
    }
    Ok(())
}

/// Port of UE 6 `Niagara.Runtime.Gpu.InstanceCounts.DrawIndirectArgs`.
fn gpu_instance_count_draw_indirect_args() -> Result<(), String> {
    let slot_counts = [5u32, 9u32, 0u32];
    const CULLED_COUNT: u32 = 7;

    let mut mgr = FNiagaraGPUInstanceCountManager::new();
    mgr.resize_buffers(slot_counts.len());
    let mut count_slots = Vec::new();
    for &c in &slot_counts {
        let s = mgr.acquire_entry();
        mgr.add_instance_count_init_task(s, c);
        count_slots.push(s);
    }
    mgr.process_init_instance_count_tasks();

    let culled_entry = mgr
        .acquire_culled_entry()
        .ok_or_else(|| "AcquireCulledEntry failed".to_string())?;
    {
        let culled_buf = mgr.acquire_culled_counts_buffer();
        culled_buf.fill(CULLED_COUNT);
    }

    let cases: [(
        Option<usize>,
        u32,
        u32,
        bool,
        ENiagaraGpuComputeTickStage,
        u32,
    ); 6] = [
        (
            Some(0),
            6,
            0,
            false,
            ENiagaraGpuComputeTickStage::PreInitViews,
            5,
        ),
        (
            Some(1),
            3,
            30,
            false,
            ENiagaraGpuComputeTickStage::PostInitViews,
            9,
        ),
        (
            Some(2),
            6,
            0,
            false,
            ENiagaraGpuComputeTickStage::PreInitViews,
            0,
        ),
        (
            Some(0),
            6,
            0,
            true,
            ENiagaraGpuComputeTickStage::PreInitViews,
            10,
        ),
        (
            None,
            6,
            12,
            false,
            ENiagaraGpuComputeTickStage::PreInitViews,
            CULLED_COUNT,
        ),
        (
            Some(1),
            4,
            0,
            false,
            ENiagaraGpuComputeTickStage::PostOpaqueRender,
            9,
        ),
    ];

    let mut slots = Vec::new();
    let mut identities = HashSet::new();
    for &(slot_idx, indices, start_idx, stereo, stage, _) in &cases {
        let culled = slot_idx.is_none();
        let offset = slot_idx.map_or(culled_entry, |i| count_slots[i]);
        let slot = mgr.add_draw_indirect(
            FNiagaraDrawIndirectArgGenTaskInfo::new(offset, indices, start_idx, stereo, culled),
            stage,
        );
        identities.insert((slot.pool_index, slot.offset));
        slots.push(slot);
    }
    let dup = mgr.add_draw_indirect(
        FNiagaraDrawIndirectArgGenTaskInfo::new(count_slots[0], 6, 0, false, false),
        ENiagaraGpuComputeTickStage::PreInitViews,
    );
    if dup != slots[0] || identities.len() != cases.len() {
        return Err("DrawIndirect deduplication or distinct slot count mismatch".to_string());
    }

    mgr.update_draw_indirect_buffers(ENiagaraGPUCountUpdatePhase::PreOpaque);
    for (i, &(_, indices, start_idx, _, stage, expected_count)) in cases.iter().enumerate() {
        let actual = mgr
            .get_draw_indirect_args(slots[i])
            .ok_or_else(|| format!("Missing PreOpaque draw indirect slot {i}"))?;
        let expected = if stage == ENiagaraGpuComputeTickStage::PostOpaqueRender {
            FDrawIndirectArgs::default()
        } else {
            FDrawIndirectArgs {
                index_count_per_instance: indices,
                instance_count: expected_count,
                start_index_location: start_idx,
                base_vertex_location: 0,
                start_instance_location: 0,
            }
        };
        if actual != expected {
            return Err(format!(
                "PreOpaque DrawIndirect mismatch on case {i}: got {actual:?}, expected {expected:?}"
            ));
        }
    }

    mgr.update_draw_indirect_buffers(ENiagaraGPUCountUpdatePhase::PostOpaque);
    for (i, &(_, indices, start_idx, _, _, expected_count)) in cases.iter().enumerate() {
        let actual = mgr
            .get_draw_indirect_args(slots[i])
            .ok_or_else(|| format!("Missing PostOpaque draw indirect slot {i}"))?;
        let expected = FDrawIndirectArgs {
            index_count_per_instance: indices,
            instance_count: expected_count,
            start_index_location: start_idx,
            base_vertex_location: 0,
            start_instance_location: 0,
        };
        if actual != expected {
            return Err(format!(
                "PostOpaque DrawIndirect mismatch on case {i}: got {actual:?}, expected {expected:?}"
            ));
        }
    }
    Ok(())
}

/// Distinct deterministic float test value matching UE 6 `NiagaraDataSetTestsLocal::FloatValue`.
fn ds_float_val(comp: usize, id: u32) -> f32 {
    100.0 * (comp as f32 + 1.0) + (id as f32) + 0.5
}

/// Distinct deterministic int test value matching UE 6 `NiagaraDataSetTestsLocal::IntValue`.
fn ds_int_val(comp: usize, id: u32) -> i32 {
    1000 * (comp as i32 + 1) + (id as i32)
}

/// Distinct deterministic half-exact test value matching UE 6 `NiagaraDataSetTestsLocal::HalfValue`.
fn ds_half_val(comp: usize, id: u32) -> f32 {
    32.0 * (comp as f32 + 1.0) + (id as f32) + 0.25
}

/// Fill one instance slot with deterministic float, int32, and half components.
fn fill_ds_instance(buf: &mut FNiagaraDataBuffer, slot: usize, identity: u32) {
    for c in 0..NUM_FLOAT_COMPS {
        if let Some(arr) = buf.get_float_component_mut(c) {
            arr[slot] = ds_float_val(c, identity).to_bits();
        }
    }
    for c in 0..NUM_INT_COMPS {
        if let Some(arr) = buf.get_int32_component_mut(c) {
            arr[slot] = ds_int_val(c, identity) as u32;
        }
    }
    for c in 0..NUM_HALF_COMPS {
        if let Some(arr) = buf.get_half_component_mut(c) {
            arr[slot] = u32::from(store_half(ds_half_val(c, identity)));
        }
    }
}

/// Assert every float, int32, and half component at `slot` equals `identity`.
fn assert_ds_instance(
    label: &str,
    buf: &FNiagaraDataBuffer,
    slot: usize,
    identity: u32,
) -> Result<(), String> {
    for c in 0..NUM_FLOAT_COMPS {
        let got = buf
            .get_float_component(c)
            .and_then(|s| s.get(slot))
            .map(|&w| f32::from_bits(w))
            .unwrap_or(f32::NAN);
        let exp = ds_float_val(c, identity);
        if got != exp {
            return Err(format!(
                "{label}: float[{c}][{slot}] got {got}, expected {exp}"
            ));
        }
    }
    for c in 0..NUM_INT_COMPS {
        let got = buf
            .get_int32_component(c)
            .and_then(|s| s.get(slot))
            .map(|&w| w as i32)
            .unwrap_or(i32::MIN);
        let exp = ds_int_val(c, identity);
        if got != exp {
            return Err(format!(
                "{label}: int[{c}][{slot}] got {got}, expected {exp}"
            ));
        }
    }
    for c in 0..NUM_HALF_COMPS {
        let got = buf
            .get_half_component(c)
            .and_then(|s| s.get(slot))
            .map(|&w| load_half(w as u16))
            .unwrap_or(f32::NAN);
        let exp = ds_half_val(c, identity);
        if got != exp {
            return Err(format!(
                "{label}: half[{c}][{slot}] got {got}, expected {exp}"
            ));
        }
    }
    Ok(())
}

/// Construct the 7-float / 2-int / 2-half compiled dataset layout from UE 6 `NiagaraDataSetTests`.
fn make_test_compiled_dataset() -> Result<Arc<FNiagaraDataSetCompiledData>, String> {
    let mut cd = FNiagaraDataSetCompiledData::new();
    cd.sim_target = ENiagaraSimTarget::CPUSim;
    type VarLayoutSpec<'a> = (&'a str, &'a str, u32, u32, u32, u32, u32, u32);
    let specs: [VarLayoutSpec<'_>; 7] = [
        ("Test.A", "Float", 0, 0, 0, 1, 0, 0),
        ("Test.B", "Int", 0, 0, 0, 0, 1, 0),
        ("Test.C", "Half", 0, 0, 0, 0, 0, 1),
        ("Test.D", "Vec3", 1, 0, 0, 3, 0, 0),
        ("Test.E", "Position", 4, 0, 0, 3, 0, 0),
        ("Test.F", "Int", 0, 1, 0, 0, 1, 0),
        ("Test.G", "Half", 0, 0, 1, 0, 0, 1),
    ];
    for (name, ty, fs, is, hs, fc, ic, hc) in specs {
        cd.variables.push(FNiagaraVariableBase {
            name: name.to_string(),
            type_name: ty.to_string(),
            ..Default::default()
        });
        let mut layout = FNiagaraVariableLayoutInfo::default();
        layout.set_float_component_start(fs)?;
        layout.set_int32_component_start(is)?;
        layout.set_half_component_start(hs)?;
        layout.layout_info.float_components = fc;
        layout.layout_info.int32_components = ic;
        layout.layout_info.half_components = hc;
        cd.variable_layouts.push(layout);
    }
    cd.total_float_components = NUM_FLOAT_COMPS as u32;
    cd.total_int32_components = NUM_INT_COMPS as u32;
    cd.total_half_components = NUM_HALF_COMPS as u32;
    Ok(Arc::new(cd))
}

/// Port of UE 6 `Niagara.Runtime.DataSet` CPU storage contracts (double-buffer, grow, kill, copy, transfer).
fn data_set_cpu_storage_contracts() -> Result<(), String> {
    let cd = make_test_compiled_dataset()?;

    // 1. BeginSimulate/EndSimulate(false) preserves current buffer; EndSimulate(true) promotes destination.
    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(cd.clone()), 2);
    {
        let buf = ds.begin_simulate(true)?;
        buf.allocate(3, false);
        buf.set_num_instances(3);
        for i in 0..3 {
            fill_ds_instance(buf, i, i as u32);
        }
    }
    ds.end_simulate(true)?;
    {
        let buf = ds.begin_simulate(true)?;
        buf.allocate(2, false);
        buf.set_num_instances(2);
        fill_ds_instance(buf, 0, 40);
        fill_ds_instance(buf, 1, 41);
    }
    ds.end_simulate(false)?;
    let cur = ds
        .get_current_data()
        .ok_or_else(|| "Missing current data after EndSimulate(false)".to_string())?;
    if cur.get_num_instances() != 3 {
        return Err("EndSimulate(false) overwrote current buffer".to_string());
    }
    assert_ds_instance("EndSimulate(false) preserves slot 2", cur, 2, 2)?;

    // 2. KillInstance moves final instance across all component banks into the killed slot.
    let mut kill_buf = FNiagaraDataBuffer::new(cd.clone());
    kill_buf.allocate(4, false);
    kill_buf.set_num_instances(4);
    for i in 0..4 {
        fill_ds_instance(&mut kill_buf, i, i as u32);
    }
    kill_buf.kill_instance(1);
    if kill_buf.get_num_instances() != 3 {
        return Err("KillInstance did not decrement count".to_string());
    }
    assert_ds_instance("KillInstance slot 1 gets former last", &kill_buf, 1, 3)?;
    assert_ds_instance("KillInstance slot 0 untouched", &kill_buf, 0, 0)?;
    assert_ds_instance("KillInstance slot 2 untouched", &kill_buf, 2, 2)?;

    // 3. CopyTo copies source 2..4 to dest 1..3 while keeping dest slot 0.
    let mut src_buf = FNiagaraDataBuffer::new(cd.clone());
    src_buf.allocate(6, false);
    src_buf.set_num_instances(6);
    for i in 0..6 {
        fill_ds_instance(&mut src_buf, i, i as u32);
    }
    let mut dst_buf = FNiagaraDataBuffer::new(cd.clone());
    dst_buf.allocate(16, false);
    dst_buf.set_num_instances(3);
    for i in 0..3 {
        fill_ds_instance(&mut dst_buf, i, i as u32);
    }
    src_buf.copy_to(&mut dst_buf, 2, 1, 3);
    if dst_buf.get_num_instances() != 4 || src_buf.get_num_instances() != 6 {
        return Err("CopyTo instance count mismatch".to_string());
    }
    assert_ds_instance("CopyTo keeps dest slot 0", &dst_buf, 0, 0)?;
    for off in 0..3 {
        assert_ds_instance("CopyTo range", &dst_buf, 1 + off, 2 + off as u32)?;
    }

    // 4. TransferInstance appends to target, removes from source, and rejects out-of-range indices.
    let mut t_src = FNiagaraDataBuffer::new(cd.clone());
    t_src.allocate(4, false);
    t_src.set_num_instances(4);
    for i in 0..4 {
        fill_ds_instance(&mut t_src, i, i as u32);
    }
    let mut t_dst = FNiagaraDataBuffer::new(cd);
    t_dst.allocate(16, false);
    t_dst.set_num_instances(2);
    fill_ds_instance(&mut t_dst, 0, 0);
    fill_ds_instance(&mut t_dst, 1, 21);
    let new_idx = t_dst.transfer_instance(&mut t_src, 1, true);
    if new_idx != 2 || t_dst.get_num_instances() != 3 || t_src.get_num_instances() != 3 {
        return Err("TransferInstance count or returned index mismatch".to_string());
    }
    assert_ds_instance("TransferInstance appended slot", &t_dst, 2, 1)?;
    assert_ds_instance("TransferInstance existing slot", &t_dst, 1, 21)?;
    assert_ds_instance("TransferInstance source gap filled by last", &t_src, 1, 3)?;
    if t_dst.transfer_instance(&mut t_src, 7, true) != -1 || t_dst.get_num_instances() != 3 {
        return Err("TransferInstance out-of-range check failed".to_string());
    }
    Ok(())
}

/// Port of UE 6 `Niagara.Runtime.DataChannels.Routing` AlignedStatic and Dynamic island specs.
fn data_channel_islands_routing_contracts() -> Result<(), String> {
    let cell_a = [1100.0, 1100.0, 1100.0];
    let cell_b = [1400.0, 1300.0, 1200.0];
    let far_pt = [26100.0, 1100.0, 1100.0];

    let ch = UNiagaraDataChannel::new(
        1,
        "NDC_RoutingTest",
        vec![FNiagaraDataChannelNamedVariable::new(
            "Value",
            FNiagaraTypeDefinition::Float,
        )],
    );

    // AlignedStatic mode.
    let mut cfg_static = UNiagaraDataChannelIslands::new(ch.clone());
    cfg_static.mode = ENiagaraDataChannelIslandMode::AlignedStatic;
    let mut static_handler = UNiagaraDataChannelHandlerIslands::init(cfg_static);
    let w_a = static_handler.find_or_create_island(cell_a, ENiagaraResourceAccess::WriteOnly);
    let r_b = static_handler.find_or_create_island(cell_b, ENiagaraResourceAccess::ReadOnly);
    let w_far = static_handler.find_or_create_island(far_pt, ENiagaraResourceAccess::WriteOnly);
    let r_far = static_handler.find_or_create_island(
        [far_pt[0] + 50.0, far_pt[1] + 50.0, far_pt[2] + 50.0],
        ENiagaraResourceAccess::ReadOnly,
    );
    if w_a.is_none() || r_b != w_a || w_far == w_a || r_far != w_far {
        return Err(format!(
            "AlignedStatic island routing mismatch: w_a={w_a:?} r_b={r_b:?} w_far={w_far:?} r_far={r_far:?}"
        ));
    }

    // Dynamic mode: +1500 grows existing island, +25000 exceeds max_extents (5000) -> new island.
    let mut cfg_dyn = UNiagaraDataChannelIslands::new(ch);
    cfg_dyn.mode = ENiagaraDataChannelIslandMode::Dynamic;
    let mut dyn_handler = UNiagaraDataChannelHandlerIslands::init(cfg_dyn);
    let grow_pt = [cell_a[0] + 1500.0, cell_a[1], cell_a[2]];
    let first = dyn_handler.find_or_create_island(cell_a, ENiagaraResourceAccess::WriteOnly);
    let grown = dyn_handler.find_or_create_island(grow_pt, ENiagaraResourceAccess::WriteOnly);
    let read_grown = dyn_handler.find_or_create_island(grow_pt, ENiagaraResourceAccess::ReadOnly);
    let far = dyn_handler.find_or_create_island(far_pt, ENiagaraResourceAccess::WriteOnly);
    if first.is_none() || grown != first || read_grown != first || far == first || far.is_none() {
        return Err(format!(
            "Dynamic island growth routing mismatch: first={first:?} grown={grown:?} read={read_grown:?} far={far:?}"
        ));
    }
    Ok(())
}

/// Port of UE 6 `Niagara.Runtime.Scalability.Culling` `GetLODDistance` and `MaxInstances` pre-cull contracts.
fn scalability_lod_distance_and_pre_cull_contracts() -> Result<(), String> {
    let mut wm = FNiagaraWorldManager::new(ENiagaraPoolWorldType::Game);
    let loc = [100.0, 200.0, 300.0];
    if wm.get_lod_distance(loc) != 0.0 {
        return Err("Without view points LOD distance must be 0".to_string());
    }
    wm.set_cached_views(vec![
        FNiagaraCachedViewInfo {
            view_origin: [loc[0], loc[1], loc[2] + 500.0],
            ..Default::default()
        },
        FNiagaraCachedViewInfo {
            view_origin: [loc[0] + 30.0, loc[1] + 40.0, loc[2]],
            ..Default::default()
        },
        FNiagaraCachedViewInfo {
            view_origin: [loc[0] + 300.0, loc[1] + 400.0, loc[2]],
            ..Default::default()
        },
    ]);
    let lod = wm.get_lod_distance(loc);
    if (lod - 50.0).abs() > 1.0e-6 {
        return Err(format!(
            "GetLODDistance nearest-view mismatch: got {lod}, expected 50.0"
        ));
    }

    let mut et = effect_type::UNiagaraEffectType::default();
    et.system_scalability_settings
        .push(effect_type::FNiagaraSystemScalabilitySettings {
            b_cull_max_instance_count: true,
            max_instances: 1,
            ..Default::default()
        });
    if wm.should_pre_cull(1, &et, 10, loc) {
        return Err("First spawn under MaxInstances=1 should not be pre-culled".to_string());
    }
    let handle = wm.register_with_scalability_manager(
        1,
        &et,
        10,
        effect_type::FNiagaraScalabilityManagedEntry::default(),
    );
    if !wm.should_pre_cull(1, &et, 10, loc) {
        return Err("Second spawn over MaxInstances=1 must be pre-culled".to_string());
    }
    wm.unregister_with_scalability_manager(1, handle);
    if wm.should_pre_cull(1, &et, 10, loc) {
        return Err("Spawn after unregistering running instance must be allowed again".to_string());
    }
    Ok(())
}
