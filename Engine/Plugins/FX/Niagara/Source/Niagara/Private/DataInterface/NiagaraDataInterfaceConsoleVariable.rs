use crate::niagara_platform_set::{FNiagaraCVarValue, FNiagaraPlatformSet};
use hashbrown::HashMap;
use std::fmt::Write as _;

/// Supported console variable query functions matching `NDIConsoleVariableLocal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EConsoleVariableQueryKind {
    Float,
    Int,
    Bool,
}

impl EConsoleVariableQueryKind {
    /// Parse a UE DI function name into its query kind.
    pub fn from_function_name(name: &str) -> Option<Self> {
        match name {
            "GetConsoleVariableFloat" => Some(Self::Float),
            "GetConsoleVariableInt" => Some(Self::Int),
            "GetConsoleVariableBool" => Some(Self::Bool),
            _ => None,
        }
    }
}

/// Single bound console variable slot tracked on the game thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FConsoleVariableBindingEntry {
    pub cvar_name: String,
    pub kind: EConsoleVariableQueryKind,
    pub value_offset: usize,
    pub valid: bool,
}

/// Game-thread per-instance CVar cache matching `NDIConsoleVariableLocal::FInstanceData_GameThread`.
#[derive(Clone, Debug, Default)]
pub struct FNDIConsoleVariableInstanceDataGT {
    pub bindings: Vec<FConsoleVariableBindingEntry>,
    pub console_variable_data: Vec<u32>,
    pub gpu_valid_and_remap: Vec<(bool, Option<usize>)>,
}

impl FNDIConsoleVariableInstanceDataGT {
    /// Register a CVar read slot validating type against `FNiagaraPlatformSet` CVar registry matching `AddConsoleVariable`.
    pub fn add_console_variable(
        &mut self,
        kind: EConsoleVariableQueryKind,
        cvar_name: &str,
    ) -> (bool, usize) {
        let valid = matches!(
            (kind, FNiagaraPlatformSet::get_cvar(cvar_name)),
            (
                EConsoleVariableQueryKind::Float,
                Some(FNiagaraCVarValue::Float(_))
            ) | (
                EConsoleVariableQueryKind::Int,
                Some(FNiagaraCVarValue::Int(_))
            ) | (
                EConsoleVariableQueryKind::Bool,
                Some(FNiagaraCVarValue::Bool(_))
            )
        );
        let offset = self.console_variable_data.len();
        self.console_variable_data.push(0);
        if valid {
            self.bindings.push(FConsoleVariableBindingEntry {
                cvar_name: cvar_name.to_string(),
                kind,
                value_offset: offset,
                valid: true,
            });
        }
        (valid, offset)
    }

    /// Refresh all valid bound CVar values into `console_variable_data` matching `PerInstanceTick`.
    pub fn refresh_values(&mut self) {
        for entry in &self.bindings {
            if !entry.valid {
                continue;
            }
            if let Some(val) = FNiagaraPlatformSet::get_cvar(&entry.cvar_name) {
                let raw = match (entry.kind, val) {
                    (EConsoleVariableQueryKind::Float, FNiagaraCVarValue::Float(f)) => f.to_bits(),
                    (EConsoleVariableQueryKind::Int, FNiagaraCVarValue::Int(i)) => i as u32,
                    (EConsoleVariableQueryKind::Bool, FNiagaraCVarValue::Bool(b)) => u32::from(b),
                    _ => continue,
                };
                if let Some(slot) = self.console_variable_data.get_mut(entry.value_offset) {
                    *slot = raw;
                }
            }
        }
    }
}

/// Render-thread proxy storing packed `[valid, bits]` uint32 buffers matching `NDIConsoleVariableLocal::FNDIProxy`.
#[derive(Clone, Debug, Default)]
pub struct FNDIConsoleVariableProxy {
    pub per_instance_data_rt: HashMap<u64, Vec<u32>>,
}

/// Console variable reader data interface matching UE `UNiagaraDataInterfaceConsoleVariable`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceConsoleVariable {
    pub b_used_with_gpu_script: bool,
    pub instance_data_gt: HashMap<u64, FNDIConsoleVariableInstanceDataGT>,
    pub proxy: FNDIConsoleVariableProxy,
}

impl UNiagaraDataInterfaceConsoleVariable {
    /// Initialize per-instance data and pre-bind GPU generated function specifiers matching `InitPerInstanceData`.
    pub fn init_per_instance_data(
        &mut self,
        system_instance_id: u64,
        gpu_function_specifiers: &[(&str, &str)],
    ) -> bool {
        let mut gt = FNDIConsoleVariableInstanceDataGT::default();
        if self.b_used_with_gpu_script {
            for &(func_name, cvar_name) in gpu_function_specifiers {
                if let Some(kind) = EConsoleVariableQueryKind::from_function_name(func_name) {
                    let (valid, offset) = gt.add_console_variable(kind, cvar_name);
                    gt.gpu_valid_and_remap.push((valid, Some(offset)));
                } else {
                    gt.gpu_valid_and_remap.push((false, None));
                }
            }
        }
        self.instance_data_gt.insert(system_instance_id, gt);
        true
    }

    /// Destroy game-thread and render-thread per-instance data matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.instance_data_gt.remove(&system_instance_id);
        if self.b_used_with_gpu_script {
            self.proxy.per_instance_data_rt.remove(&system_instance_id);
        }
    }

    /// Refresh all bound CVars on game-thread tick matching `PerInstanceTick`.
    pub fn per_instance_tick(&mut self, system_instance_id: u64) -> bool {
        if let Some(gt) = self.instance_data_gt.get_mut(&system_instance_id) {
            gt.refresh_values();
        }
        false
    }

    /// Pack `[valid, bits]` pairs for GPU transfer matching `ProvidePerInstanceDataForRenderThread`.
    pub fn provide_per_instance_data_for_rt(&self, system_instance_id: u64) -> Vec<u32> {
        let Some(gt) = self.instance_data_gt.get(&system_instance_id) else {
            return vec![0, 0];
        };
        let count = gt.gpu_valid_and_remap.len();
        let mut packed = vec![0u32; count.max(1) * 2];
        for (i, &(valid, remap)) in gt.gpu_valid_and_remap.iter().enumerate() {
            packed[i * 2] = u32::from(valid);
            if let Some(idx) = remap
                && let Some(&val) = gt.console_variable_data.get(idx)
            {
                packed[i * 2 + 1] = val;
            }
        }
        packed
    }

    /// Consume packed uint32 CVar data on the render thread matching `ConsumePerInstanceDataFromGameThread`.
    pub fn consume_per_instance_data_from_gt(&mut self, system_instance_id: u64, packed: Vec<u32>) {
        self.proxy
            .per_instance_data_rt
            .insert(system_instance_id, packed);
    }

    /// Bind a CPU VM function slot and return `(valid, value_offset)`.
    pub fn bind_vm_function(
        &mut self,
        system_instance_id: u64,
        func_name: &str,
        cvar_name: &str,
    ) -> Option<(bool, usize)> {
        let kind = EConsoleVariableQueryKind::from_function_name(func_name)?;
        let gt = self.instance_data_gt.get_mut(&system_instance_id)?;
        Some(gt.add_console_variable(kind, cvar_name))
    }

    /// Read a cached float CVar at `value_offset` matching `VMGetConsoleVariable<float>`.
    pub fn vm_get_float(
        &self,
        system_instance_id: u64,
        value_offset: usize,
        valid: bool,
    ) -> (bool, f32) {
        let raw = self
            .instance_data_gt
            .get(&system_instance_id)
            .and_then(|gt| gt.console_variable_data.get(value_offset))
            .copied()
            .unwrap_or(0);
        (valid, f32::from_bits(raw))
    }

    /// Read a cached int32 CVar at `value_offset` matching `VMGetConsoleVariable<int32>`.
    pub fn vm_get_int(
        &self,
        system_instance_id: u64,
        value_offset: usize,
        valid: bool,
    ) -> (bool, i32) {
        let raw = self
            .instance_data_gt
            .get(&system_instance_id)
            .and_then(|gt| gt.console_variable_data.get(value_offset))
            .copied()
            .unwrap_or(0);
        (valid, raw as i32)
    }

    /// Read a cached bool CVar at `value_offset` matching `VMGetConsoleVariable<bool>`.
    pub fn vm_get_bool(
        &self,
        system_instance_id: u64,
        value_offset: usize,
        valid: bool,
    ) -> (bool, bool) {
        let raw = self
            .instance_data_gt
            .get(&system_instance_id)
            .and_then(|gt| gt.console_variable_data.get(value_offset))
            .copied()
            .unwrap_or(0);
        (valid, raw != 0)
    }

    /// Emit HLSL parameter buffer declaration matching `GetParameterDefinitionHLSL`.
    pub fn get_parameter_definition_hlsl(symbol: &str) -> String {
        format!("Buffer<uint>\t{symbol}_ConsoleVariableData;\n")
    }

    /// Emit HLSL function body matching `GetFunctionHLSL`.
    pub fn get_function_hlsl(
        symbol: &str,
        definition_name: &str,
        instance_name: &str,
        func_instance_index: usize,
        out_hlsl: &mut String,
    ) -> bool {
        let i0 = func_instance_index * 2;
        let i1 = i0 + 1;
        match EConsoleVariableQueryKind::from_function_name(definition_name) {
            Some(EConsoleVariableQueryKind::Float) => {
                let _ = writeln!(
                    out_hlsl,
                    "void {instance_name}(out bool bSuccess, out float Value)"
                );
                let _ = writeln!(out_hlsl, "{{");
                let _ = writeln!(
                    out_hlsl,
                    "\tbSuccess = {symbol}_ConsoleVariableData[{i0}] != 0;"
                );
                let _ = writeln!(
                    out_hlsl,
                    "\tValue = asfloat({symbol}_ConsoleVariableData[{i1}]);"
                );
                let _ = writeln!(out_hlsl, "}}");
                true
            }
            Some(EConsoleVariableQueryKind::Int) => {
                let _ = writeln!(
                    out_hlsl,
                    "void {instance_name}(out bool bSuccess, out int Value)"
                );
                let _ = writeln!(out_hlsl, "{{");
                let _ = writeln!(
                    out_hlsl,
                    "\tbSuccess = {symbol}_ConsoleVariableData[{i0}] != 0;"
                );
                let _ = writeln!(out_hlsl, "\tValue = {symbol}_ConsoleVariableData[{i1}];");
                let _ = writeln!(out_hlsl, "}}");
                true
            }
            Some(EConsoleVariableQueryKind::Bool) => {
                let _ = writeln!(
                    out_hlsl,
                    "void {instance_name}(out bool bSuccess, out bool Value)"
                );
                let _ = writeln!(out_hlsl, "{{");
                let _ = writeln!(
                    out_hlsl,
                    "\tbSuccess = {symbol}_ConsoleVariableData[{i0}] != 0;"
                );
                let _ = writeln!(
                    out_hlsl,
                    "\tValue = {symbol}_ConsoleVariableData[{i1}] != 0;"
                );
                let _ = writeln!(out_hlsl, "}}");
                true
            }
            None => false,
        }
    }
}
