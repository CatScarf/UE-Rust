use crate::niagara_constants::{
    EMITTER_NAMESPACE_STRING, INTERNAL_NAMESPACE_STRING, PARAMETER_COLLECTION_NAMESPACE_STRING,
    USER_NAMESPACE_STRING,
};
use crate::niagara_types::replace_root_namespace;
use hashbrown::{HashMap, HashSet};

/// Type and name pair identifying a Niagara parameter variable.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FNiagaraVariableKey {
    pub type_name: String,
    pub name: String,
}

impl FNiagaraVariableKey {
    /// Construct a variable key from type and parameter name.
    pub fn new(type_name: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            type_name: type_name.into(),
            name: name.into(),
        }
    }
}

/// Compile-time cached data interface entry matching `FNiagaraScriptDataInterfaceInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptDataInterfaceInfo {
    pub name: String,
    pub compile_name: String,
    pub type_name: String,
    pub user_ptr_idx: i32,
    pub registered_parameter_map_read: String,
    pub registered_parameter_map_write: String,
    pub source_emitter_name: String,
    pub data_interface_id: u64,
    pub content_hash: u64,
}

/// Runtime resolved data interface entry matching `FNiagaraScriptResolvedDataInterfaceInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptResolvedDataInterfaceInfo {
    pub name: String,
    pub compile_name: String,
    pub user_ptr_idx: i32,
    pub resolved_variable: FNiagaraVariableKey,
    pub parameter_store_variable: FNiagaraVariableKey,
    pub b_is_internal: bool,
    pub resolved_data_interface_id: u64,
    pub resolved_source_emitter_name: String,
}

/// User-parameter-to-script index binding matching `FNiagaraResolvedUserDataInterfaceBinding`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraResolvedUserDataInterfaceBinding {
    pub user_parameter_index: i32,
    pub script_parameter_index: i32,
}

/// Resolved per-script data interface table matching `FNiagaraScriptRuntimeCompiledData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptRuntimeCompiledData {
    pub sim_target_is_gpu: bool,
    pub resolved_data_interfaces: Vec<FNiagaraScriptResolvedDataInterfaceInfo>,
    pub resolved_user_data_interface_bindings: Vec<FNiagaraResolvedUserDataInterfaceBinding>,
}

/// Script lookup key matching `FNiagaraScriptDataKey`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FNiagaraScriptDataKey {
    pub emitter_id: u128,
    pub usage: String,
    pub usage_id: u128,
}

/// Script descriptor supplied to the DI resolver.
#[derive(Clone, Debug, Default)]
pub struct FResolveScriptInput {
    pub usage: String,
    pub usage_id: u128,
    pub cached_default_data_interfaces: Vec<FNiagaraScriptDataInterfaceInfo>,
}

/// Emitter descriptor supplied to the DI resolver.
#[derive(Clone, Debug, Default)]
pub struct FResolveEmitterInput {
    pub emitter_id: u128,
    pub unique_instance_name: String,
    pub b_is_enabled: bool,
    pub b_interpolated_spawning: bool,
    pub sim_target_is_gpu: bool,
    pub spawn_script: Option<FResolveScriptInput>,
    pub update_script: Option<FResolveScriptInput>,
    pub gpu_script: Option<FResolveScriptInput>,
    pub event_scripts: Vec<FResolveScriptInput>,
    pub sim_stage_scripts: Vec<FResolveScriptInput>,
}

/// User parameter DI assignment on the owning system instance parameter store.
#[derive(Clone, Debug, Default)]
pub struct FUserParameterDIEntry {
    pub variable: FNiagaraVariableKey,
    pub offset: i32,
    pub data_interface_id: u64,
    pub content_hash: u64,
}

/// System-wide input bundle for `resolve_dis`.
#[derive(Clone, Debug, Default)]
pub struct FResolveSystemInput {
    pub user_parameters: Vec<FUserParameterDIEntry>,
    pub system_spawn_script: Option<FResolveScriptInput>,
    pub system_update_script: Option<FResolveScriptInput>,
    pub emitters: Vec<FResolveEmitterInput>,
}

#[derive(Clone, Debug)]
struct FDataInterfaceSourcePair {
    data_interface_id: u64,
    type_name: String,
    content_hash: u64,
    source_name: String,
    source_emitter_name: String,
}

/// Return true when an existing assignment matches a new DI by source emitter, class, and content.
fn is_assignment_equivalent(
    assignment: &FDataInterfaceSourcePair,
    type_name: &str,
    data_interface_id: u64,
    content_hash: u64,
    source_emitter_name: &str,
) -> bool {
    if assignment.source_emitter_name != source_emitter_name {
        return false;
    }
    if assignment.data_interface_id == data_interface_id && data_interface_id != 0 {
        return true;
    }
    assignment.type_name == type_name && assignment.content_hash == content_hash
}

/// Replace `<EmitterName>.` prefix with `Emitter.` when `emitter_name` is non-empty.
fn alias_emitter_name_to_emitter(
    var: &FNiagaraVariableKey,
    emitter_name: &str,
) -> FNiagaraVariableKey {
    if !emitter_name.is_empty()
        && let Some(renamed) =
            replace_root_namespace(&var.name, emitter_name, EMITTER_NAMESPACE_STRING)
    {
        return FNiagaraVariableKey::new(var.type_name.clone(), renamed);
    }
    var.clone()
}

/// Replace `Emitter.` prefix with `<EmitterName>.` when `emitter_name` is non-empty.
fn alias_emitter_to_emitter_name(
    var: &FNiagaraVariableKey,
    emitter_name: &str,
) -> FNiagaraVariableKey {
    if !emitter_name.is_empty()
        && let Some(renamed) =
            replace_root_namespace(&var.name, EMITTER_NAMESPACE_STRING, emitter_name)
    {
        return FNiagaraVariableKey::new(var.type_name.clone(), renamed);
    }
    var.clone()
}

/// Collect parameter map reads, assignments, and bindings from one script matching `CollectDIReadsAssignmentsAndBindingsForScript`.
fn collect_for_script(
    script: &FResolveScriptInput,
    emitter_name: &str,
    out_reads: &mut HashMap<FNiagaraVariableKey, FDataInterfaceSourcePair>,
    out_assignments: &mut HashMap<FNiagaraVariableKey, FDataInterfaceSourcePair>,
    out_bindings: &mut HashMap<FNiagaraVariableKey, FNiagaraVariableKey>,
    out_errors: &mut Vec<String>,
) {
    for di in &script.cached_default_data_interfaces {
        if di.registered_parameter_map_write.is_empty() {
            continue;
        }
        let write_var = alias_emitter_name_to_emitter(
            &FNiagaraVariableKey::new(
                di.type_name.clone(),
                di.registered_parameter_map_write.clone(),
            ),
            emitter_name,
        );
        if !di.registered_parameter_map_read.is_empty() {
            let read_var = alias_emitter_to_emitter_name(
                &FNiagaraVariableKey::new(
                    di.type_name.clone(),
                    di.registered_parameter_map_read.clone(),
                ),
                emitter_name,
            );
            out_reads
                .entry(read_var.clone())
                .or_insert_with(|| FDataInterfaceSourcePair {
                    data_interface_id: di.data_interface_id,
                    type_name: di.type_name.clone(),
                    content_hash: di.content_hash,
                    source_name: di.name.clone(),
                    source_emitter_name: di.source_emitter_name.clone(),
                });
            if read_var != write_var {
                if let Some(existing) = out_bindings.get(&write_var) {
                    if *existing != read_var {
                        out_errors.push(format!(
                            "Multiple bindings for {}: first={}, current={}",
                            write_var.name, existing.name, read_var.name
                        ));
                    }
                } else {
                    out_bindings.insert(write_var.clone(), read_var);
                }
            }
        }
        if let Some(existing) = out_assignments.get(&write_var) {
            if !is_assignment_equivalent(
                existing,
                &di.type_name,
                di.data_interface_id,
                di.content_hash,
                &di.source_emitter_name,
            ) {
                out_errors.push(format!(
                    "Multiple assignments for {}: first={}, current={}",
                    write_var.name, existing.source_name, di.name
                ));
            }
        } else {
            out_assignments.insert(
                write_var,
                FDataInterfaceSourcePair {
                    data_interface_id: di.data_interface_id,
                    type_name: di.type_name.clone(),
                    content_hash: di.content_hash,
                    source_name: di.name.clone(),
                    source_emitter_name: di.source_emitter_name.clone(),
                },
            );
        }
    }
}

/// Transitive compaction of DI bindings with cycle detection matching `CompactBindings`.
pub fn compact_bindings(
    in_bindings: &HashMap<FNiagaraVariableKey, FNiagaraVariableKey>,
    out_errors: &mut Vec<String>,
) -> HashMap<FNiagaraVariableKey, FNiagaraVariableKey> {
    let mut compacted = HashMap::with_capacity(in_bindings.len());
    for source in in_bindings.keys() {
        let mut bound = source.clone();
        let mut current = Some(source);
        let mut seen: HashSet<FNiagaraVariableKey> = HashSet::new();
        while let Some(cur) = current {
            seen.insert(cur.clone());
            bound = cur.clone();
            let next = in_bindings.get(&bound);
            if let Some(n) = next
                && seen.contains(n)
            {
                out_errors.push(format!(
                    "Circular dependency for {} -> {}",
                    source.name, n.name
                ));
                break;
            }
            current = next;
        }
        compacted.insert(source.clone(), bound);
    }
    compacted
}

/// Resolve all data interfaces for one script matching `ResolveDIsForScript`.
fn resolve_dis_for_script(
    user_params: &HashMap<FNiagaraVariableKey, i32>,
    script: &FResolveScriptInput,
    emitter_name: &str,
    reads: &HashMap<FNiagaraVariableKey, FDataInterfaceSourcePair>,
    assignments: &HashMap<FNiagaraVariableKey, FDataInterfaceSourcePair>,
    compacted_bindings: &HashMap<FNiagaraVariableKey, FNiagaraVariableKey>,
) -> FNiagaraScriptRuntimeCompiledData {
    let mut resolved_list = Vec::with_capacity(script.cached_default_data_interfaces.len());
    let mut user_bindings = Vec::new();
    let mut store_vars: HashSet<FNiagaraVariableKey> = HashSet::new();
    let user_prefix = format!("{USER_NAMESPACE_STRING}.");
    let npc_prefix = format!("{PARAMETER_COLLECTION_NAMESPACE_STRING}.");

    for (idx, di) in script.cached_default_data_interfaces.iter().enumerate() {
        let mut out = FNiagaraScriptResolvedDataInterfaceInfo {
            name: di.name.clone(),
            compile_name: di.compile_name.clone(),
            user_ptr_idx: di.user_ptr_idx,
            ..Default::default()
        };
        let mut superseding_id = 0u64;

        if !di.registered_parameter_map_read.is_empty() {
            let read_var = alias_emitter_to_emitter_name(
                &FNiagaraVariableKey::new(
                    di.type_name.clone(),
                    di.registered_parameter_map_read.clone(),
                ),
                emitter_name,
            );
            let bound_var = compacted_bindings.get(&read_var).unwrap_or(&read_var);
            let bound_di = assignments.get(bound_var).or_else(|| reads.get(bound_var));
            if let Some(found) = bound_di
                && !store_vars.contains(&read_var)
            {
                out.resolved_variable = bound_var.clone();
                out.parameter_store_variable = read_var.clone();
                out.b_is_internal = false;
                out.resolved_data_interface_id = found.data_interface_id;
                out.resolved_source_emitter_name = found.source_emitter_name.clone();
                store_vars.insert(read_var.clone());
            }
            if bound_var.name.starts_with(&user_prefix)
                && let Some(&user_offset) = user_params.get(bound_var)
                && user_offset >= 0
            {
                user_bindings.push(FNiagaraResolvedUserDataInterfaceBinding {
                    user_parameter_index: user_offset,
                    script_parameter_index: idx as i32,
                });
            }
        } else if !di.registered_parameter_map_write.is_empty() {
            let write_var = FNiagaraVariableKey::new(
                di.type_name.clone(),
                di.registered_parameter_map_write.clone(),
            );
            if let Some(assigned) = assignments.get(&write_var) {
                if !store_vars.contains(&write_var) {
                    out.resolved_variable = write_var.clone();
                    out.parameter_store_variable = write_var.clone();
                    out.b_is_internal = false;
                    out.resolved_data_interface_id = assigned.data_interface_id;
                    out.resolved_source_emitter_name = assigned.source_emitter_name.clone();
                    store_vars.insert(write_var);
                } else if is_assignment_equivalent(
                    assigned,
                    &di.type_name,
                    di.data_interface_id,
                    di.content_hash,
                    &di.source_emitter_name,
                ) {
                    superseding_id = assigned.data_interface_id;
                }
            }
        }

        if out.resolved_data_interface_id == 0 {
            if out.name.starts_with(&npc_prefix) {
                let npc_var = FNiagaraVariableKey::new(di.type_name.clone(), out.name.clone());
                out.resolved_variable = npc_var.clone();
                out.parameter_store_variable = npc_var;
                out.b_is_internal = false;
                out.resolved_data_interface_id = di.data_interface_id;
                out.resolved_source_emitter_name = di.source_emitter_name.clone();
            } else {
                let internal_name = format!("{INTERNAL_NAMESPACE_STRING}.{}", out.name);
                let internal_var = FNiagaraVariableKey::new(di.type_name.clone(), internal_name);
                out.resolved_variable = internal_var.clone();
                out.parameter_store_variable = internal_var;
                out.b_is_internal = true;
                out.resolved_data_interface_id = if superseding_id != 0 {
                    superseding_id
                } else {
                    di.data_interface_id
                };
                out.resolved_source_emitter_name = di.source_emitter_name.clone();
            }
        }
        resolved_list.push(out);
    }

    FNiagaraScriptRuntimeCompiledData {
        sim_target_is_gpu: false,
        resolved_data_interfaces: resolved_list,
        resolved_user_data_interface_bindings: user_bindings,
    }
}

/// Synchronize internal data interface bindings from `sources` into `target` matching `ResolveInternalDataInterfaces`.
pub fn resolve_internal_data_interfaces(
    sources: &[&FNiagaraScriptRuntimeCompiledData],
    target: &mut FNiagaraScriptRuntimeCompiledData,
) {
    for src in sources {
        for src_di in &src.resolved_data_interfaces {
            for dst_di in &mut target.resolved_data_interfaces {
                if dst_di.b_is_internal && dst_di.name == src_di.name {
                    dst_di.resolved_data_interface_id = src_di.resolved_data_interface_id;
                    dst_di.resolved_source_emitter_name =
                        src_di.resolved_source_emitter_name.clone();
                    break;
                }
            }
        }
    }
}

/// Resolve data interface bindings across system and emitter scripts matching `FNiagaraResolveDIHelpers::ResolveDIs`.
pub fn resolve_dis(
    system: &FResolveSystemInput,
) -> (
    HashMap<FNiagaraScriptDataKey, FNiagaraScriptRuntimeCompiledData>,
    Vec<String>,
) {
    let mut errors = Vec::new();
    let mut out_map = HashMap::new();
    let mut sys_reads = HashMap::new();
    let mut sys_assignments = HashMap::new();
    let mut sys_bindings = HashMap::new();
    let mut user_offsets = HashMap::new();

    for up in &system.user_parameters {
        user_offsets.insert(up.variable.clone(), up.offset);
        if up.data_interface_id != 0 {
            sys_assignments.insert(
                up.variable.clone(),
                FDataInterfaceSourcePair {
                    data_interface_id: up.data_interface_id,
                    type_name: up.variable.type_name.clone(),
                    content_hash: up.content_hash,
                    source_name: up.variable.name.clone(),
                    source_emitter_name: String::new(),
                },
            );
        }
    }

    if let Some(s) = &system.system_spawn_script {
        collect_for_script(
            s,
            "",
            &mut sys_reads,
            &mut sys_assignments,
            &mut sys_bindings,
            &mut errors,
        );
    }
    if let Some(s) = &system.system_update_script {
        collect_for_script(
            s,
            "",
            &mut sys_reads,
            &mut sys_assignments,
            &mut sys_bindings,
            &mut errors,
        );
    }

    let sys_compacted = compact_bindings(&sys_bindings, &mut errors);
    if let Some(s) = &system.system_spawn_script {
        let data = resolve_dis_for_script(
            &user_offsets,
            s,
            "",
            &sys_reads,
            &sys_assignments,
            &sys_compacted,
        );
        out_map.insert(
            FNiagaraScriptDataKey {
                emitter_id: 0,
                usage: s.usage.clone(),
                usage_id: s.usage_id,
            },
            data,
        );
    }
    if let Some(s) = &system.system_update_script {
        let data = resolve_dis_for_script(
            &user_offsets,
            s,
            "",
            &sys_reads,
            &sys_assignments,
            &sys_compacted,
        );
        out_map.insert(
            FNiagaraScriptDataKey {
                emitter_id: 0,
                usage: s.usage.clone(),
                usage_id: s.usage_id,
            },
            data,
        );
    }

    for em in &system.emitters {
        if !em.b_is_enabled {
            continue;
        }
        let mut em_reads = sys_reads.clone();
        let mut em_assignments = sys_assignments.clone();
        let mut em_bindings = sys_bindings.clone();
        if let Some(s) = &em.spawn_script {
            collect_for_script(
                s,
                &em.unique_instance_name,
                &mut em_reads,
                &mut em_assignments,
                &mut em_bindings,
                &mut errors,
            );
        }
        if let Some(s) = &em.update_script {
            collect_for_script(
                s,
                &em.unique_instance_name,
                &mut em_reads,
                &mut em_assignments,
                &mut em_bindings,
                &mut errors,
            );
        }
        for s in &em.event_scripts {
            collect_for_script(
                s,
                &em.unique_instance_name,
                &mut em_reads,
                &mut em_assignments,
                &mut em_bindings,
                &mut errors,
            );
        }
        for s in &em.sim_stage_scripts {
            collect_for_script(
                s,
                &em.unique_instance_name,
                &mut em_reads,
                &mut em_assignments,
                &mut em_bindings,
                &mut errors,
            );
        }
        let em_compacted = compact_bindings(&em_bindings, &mut errors);

        let mut spawn_data = em.spawn_script.as_ref().map(|s| {
            resolve_dis_for_script(
                &user_offsets,
                s,
                &em.unique_instance_name,
                &em_reads,
                &em_assignments,
                &em_compacted,
            )
        });
        let update_data = em.update_script.as_ref().map(|s| {
            resolve_dis_for_script(
                &user_offsets,
                s,
                &em.unique_instance_name,
                &em_reads,
                &em_assignments,
                &em_compacted,
            )
        });
        if em.b_interpolated_spawning
            && let (Some(sp), Some(up)) = (spawn_data.as_mut(), update_data.as_ref())
        {
            resolve_internal_data_interfaces(&[up], sp);
        }
        if em.sim_target_is_gpu
            && let Some(gpu_script) = &em.gpu_script
        {
            let mut gpu_data = resolve_dis_for_script(
                &user_offsets,
                gpu_script,
                &em.unique_instance_name,
                &em_reads,
                &em_assignments,
                &em_compacted,
            );
            let stage_datas: Vec<FNiagaraScriptRuntimeCompiledData> = em
                .sim_stage_scripts
                .iter()
                .map(|s| {
                    resolve_dis_for_script(
                        &user_offsets,
                        s,
                        &em.unique_instance_name,
                        &em_reads,
                        &em_assignments,
                        &em_compacted,
                    )
                })
                .collect();
            let mut src_refs: Vec<&FNiagaraScriptRuntimeCompiledData> = Vec::new();
            if let Some(sp) = spawn_data.as_ref() {
                src_refs.push(sp);
            }
            if let Some(up) = update_data.as_ref() {
                src_refs.push(up);
            }
            for sd in &stage_datas {
                src_refs.push(sd);
            }
            resolve_internal_data_interfaces(&src_refs, &mut gpu_data);
            gpu_data.sim_target_is_gpu = true;
            out_map.insert(
                FNiagaraScriptDataKey {
                    emitter_id: em.emitter_id,
                    usage: gpu_script.usage.clone(),
                    usage_id: gpu_script.usage_id,
                },
                gpu_data,
            );
        }
        if let (Some(s), Some(data)) = (&em.spawn_script, spawn_data) {
            out_map.insert(
                FNiagaraScriptDataKey {
                    emitter_id: em.emitter_id,
                    usage: s.usage.clone(),
                    usage_id: s.usage_id,
                },
                data,
            );
        }
        if let (Some(s), Some(data)) = (&em.update_script, update_data) {
            out_map.insert(
                FNiagaraScriptDataKey {
                    emitter_id: em.emitter_id,
                    usage: s.usage.clone(),
                    usage_id: s.usage_id,
                },
                data,
            );
        }
        for s in &em.event_scripts {
            let data = resolve_dis_for_script(
                &user_offsets,
                s,
                &em.unique_instance_name,
                &em_reads,
                &em_assignments,
                &em_compacted,
            );
            out_map.insert(
                FNiagaraScriptDataKey {
                    emitter_id: em.emitter_id,
                    usage: s.usage.clone(),
                    usage_id: s.usage_id,
                },
                data,
            );
        }
    }

    (out_map, errors)
}
