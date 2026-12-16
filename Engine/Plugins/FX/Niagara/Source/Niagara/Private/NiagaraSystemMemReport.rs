/// Memory report detail mode matching `FNiagaraSystemMemReport::EReportType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraMemReportType {
    #[default]
    Basic = 0,
    Verbose = 1,
}

/// Subobject category inspected by `FNiagaraSystemMemReport`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EMemReportObjectKind {
    System,
    Emitter,
    Script,
    DataInterface,
    #[default]
    Other,
}

/// Input object hierarchy node scanned by `FNiagaraSystemMemReport::GenerateReport`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraMemObjectSnapshot {
    pub object_name: String,
    pub object_class: String,
    pub kind: EMemReportObjectKind,
    pub resource_size_bytes: u64,
    pub is_editor_only: bool,
    pub needs_load_for_client: bool,
    pub needs_load_for_server: bool,
    pub referenced_editor_only: bool,
    pub referenced_runtime: bool,
    pub byte_code_bytes: u64,
    pub rapid_iteration_bytes: u64,
    pub exec_param_store_bytes: u64,
    pub sub_objects: Vec<FNiagaraMemObjectSnapshot>,
}

/// Flattened output row matching `FNiagaraSystemMemReport::FNode`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraMemReportNode {
    pub object_name: String,
    pub object_class: String,
    pub depth: u32,
    pub exclusive_size_bytes: u64,
    pub inclusive_size_bytes: u64,
}

/// Parsed console arguments for `NiagaraReportSystemMemory`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraMemReportConsoleArgs {
    pub report_type: ENiagaraMemReportType,
    pub wildcard_filter: String,
}

/// Niagara system memory breakdown generator matching UE `FNiagaraSystemMemReport`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSystemMemReport {
    pub nodes: Vec<FNiagaraMemReportNode>,
    pub data_interface_size_bytes: u64,
}

impl FNiagaraSystemMemReport {
    /// Parse `-filter=` and `-type=` CLI arguments matching `CmdReportSystemMem`.
    pub fn parse_console_args(args: &[&str]) -> FNiagaraMemReportConsoleArgs {
        let mut parsed = FNiagaraMemReportConsoleArgs::default();
        for &arg in args {
            if let Some(f) = arg.strip_prefix("-filter=") {
                parsed.wildcard_filter = f.to_string();
            } else if let Some(t) = arg.strip_prefix("-type=") {
                let raw = t.parse::<i32>().unwrap_or(0).clamp(0, 1);
                parsed.report_type = if raw == 1 {
                    ENiagaraMemReportType::Verbose
                } else {
                    ENiagaraMemReportType::Basic
                };
            }
        }
        parsed
    }

    /// Generate memory breakdown nodes matching `FNiagaraSystemMemReport::GenerateReport`.
    pub fn generate_report(
        &mut self,
        report_type: ENiagaraMemReportType,
        root: &FNiagaraMemObjectSnapshot,
    ) {
        self.nodes.clear();
        self.data_interface_size_bytes = 0;
        self.gather_resource_memory(report_type, root, 0);
    }

    /// Recursively compute exclusive/inclusive memory bytes matching `GatherResourceMemory`.
    fn gather_resource_memory(
        &mut self,
        report_type: ENiagaraMemReportType,
        obj: &FNiagaraMemObjectSnapshot,
        depth: u32,
    ) -> u64 {
        let node_index = self.nodes.len();
        self.nodes.push(FNiagaraMemReportNode {
            object_name: obj.object_name.clone(),
            object_class: obj.object_class.clone(),
            depth,
            exclusive_size_bytes: obj.resource_size_bytes,
            inclusive_size_bytes: obj.resource_size_bytes,
        });

        if report_type == ENiagaraMemReportType::Verbose && obj.kind == EMemReportObjectKind::Script
        {
            for &(label, bytes) in &[
                ("ByteCode", obj.byte_code_bytes),
                ("RapidIterationParameters", obj.rapid_iteration_bytes),
                ("ScriptExecutionParamStore", obj.exec_param_store_bytes),
            ] {
                if bytes > 0 || label != "ScriptExecutionParamStore" {
                    self.nodes.push(FNiagaraMemReportNode {
                        object_name: label.to_string(),
                        object_class: String::new(),
                        depth: depth + 1,
                        exclusive_size_bytes: bytes,
                        inclusive_size_bytes: bytes,
                    });
                    self.nodes[node_index].exclusive_size_bytes = self.nodes[node_index]
                        .exclusive_size_bytes
                        .saturating_sub(bytes);
                }
            }
        }

        for sub in &obj.sub_objects {
            if should_skip_editor_only(sub) {
                continue;
            }
            let child_inc = self.gather_resource_memory(report_type, sub, depth + 1);
            self.nodes[node_index].inclusive_size_bytes += child_inc;
        }

        if obj.kind == EMemReportObjectKind::DataInterface {
            self.data_interface_size_bytes += self.nodes[node_index].inclusive_size_bytes;
        }

        let inclusive = self.nodes[node_index].inclusive_size_bytes;
        if report_type == ENiagaraMemReportType::Basic
            && !matches!(
                obj.kind,
                EMemReportObjectKind::System | EMemReportObjectKind::Emitter
            )
        {
            self.nodes.truncate(node_index);
        }
        inclusive
    }
}

/// Filter editor-only subobjects matching `RemoveEditorOnlyObjects`.
fn should_skip_editor_only(sub: &FNiagaraMemObjectSnapshot) -> bool {
    if sub.is_editor_only || (!sub.needs_load_for_client && !sub.needs_load_for_server) {
        return true;
    }
    sub.referenced_editor_only && !sub.referenced_runtime
}
