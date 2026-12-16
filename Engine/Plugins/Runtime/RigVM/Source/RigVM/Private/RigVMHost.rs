use crate::rig_vm_asset_user_data::UNameSpacedUserData;
use crate::rig_vm_debug_info::FRigVMDebugInfo;
use crate::rig_vm_external_variable::FRigVMExternalVariable;
use crate::rig_vm_property_bag::FRigVMPropertyBag;
use crate::rig_vm_variable_description::FRigVMPropertyDescription;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicI32, Ordering};

/// Override root path constants matching UE 6 RigVMVariableOverrides.
pub const OVERRIDE_BAG_ROOT_PATH: &str = "Variables->";
pub const OVERRIDE_NO_ROOT_PATH: &str = "";

static CVAR_RIG_VM_DISABLE_EXECUTION_ALL: AtomicI32 = AtomicI32::new(0);
static CVAR_RIG_VM_ENABLE_NATIVIZED_VMS: AtomicI32 = AtomicI32::new(1);

/// Return whether global RigVM execution is disabled.
pub fn is_execution_disabled_globally() -> bool {
    CVAR_RIG_VM_DISABLE_EXECUTION_ALL.load(Ordering::Relaxed) != 0
}

/// Toggle global RigVM execution disable switch and return the previous value.
pub fn set_execution_disabled_globally(disabled: bool) -> bool {
    CVAR_RIG_VM_DISABLE_EXECUTION_ALL.swap(i32::from(disabled), Ordering::Relaxed) != 0
}

/// Return whether nativized VMs are enabled globally.
pub fn are_nativized_vms_enabled() -> bool {
    CVAR_RIG_VM_ENABLE_NATIVIZED_VMS.load(Ordering::Relaxed) != 0
}

/// Runtime VM limits and validation toggles matching UE 6 FRigVMRuntimeSettings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMRuntimeSettings {
    pub maximum_array_size: i32,
    pub enable_profiling: bool,
}

impl Default for FRigVMRuntimeSettings {
    /// Construct default runtime settings matching UE 6 (MaximumArraySize = 2048).
    fn default() -> Self {
        Self {
            maximum_array_size: 2048,
            enable_profiling: false,
        }
    }
}

/// User-defined type tracking table matching UE 6 FRigVMUserDefinedTypesInfo.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMUserDefinedTypesInfo {
    pub struct_guid_to_path_name: BTreeMap<String, String>,
    pub enum_to_path_name: BTreeMap<String, String>,
    pub types_in_use: HashSet<String>,
}

/// Runtime host object driving RigVM event execution and variables matching UE 6 URigVMHost.
#[derive(Debug, Clone)]
pub struct URigVMHost {
    pub class_name: String,
    pub is_blueprint_independent: bool,
    pub vm_runtime_settings: FRigVMRuntimeSettings,
    pub user_defined_types: FRigVMUserDefinedTypesInfo,
    pub variables: FRigVMPropertyBag,
    pub supported_events: Vec<String>,
    pub event_queue: Vec<String>,
    pub event_queue_to_run_once: Vec<String>,
    pub asset_user_data: Vec<UNameSpacedUserData>,
    pub debug_info: FRigVMDebugInfo,
    absolute_time: f32,
    delta_time: f32,
    frames_per_second: f32,
    requires_init_execution: bool,
    read_only: bool,
    playing_rewind_debug_trace: bool,
    executed_events_log: Vec<String>,
}

impl Default for URigVMHost {
    /// Construct a default RigVM host initialized at 60 FPS awaiting first init execution.
    fn default() -> Self {
        Self {
            class_name: "RigVMHost".to_string(),
            is_blueprint_independent: true,
            vm_runtime_settings: FRigVMRuntimeSettings::default(),
            user_defined_types: FRigVMUserDefinedTypesInfo::default(),
            variables: FRigVMPropertyBag::new(),
            supported_events: Vec::new(),
            event_queue: Vec::new(),
            event_queue_to_run_once: Vec::new(),
            asset_user_data: Vec::new(),
            debug_info: FRigVMDebugInfo::new(),
            absolute_time: 0.0,
            delta_time: 1.0 / 60.0,
            frames_per_second: 60.0,
            requires_init_execution: true,
            read_only: false,
            playing_rewind_debug_trace: false,
            executed_events_log: Vec::new(),
        }
    }
}

impl URigVMHost {
    /// Construct a new named RigVM host instance.
    pub fn new(class_name: impl Into<String>) -> Self {
        Self {
            class_name: class_name.into(),
            ..Self::default()
        }
    }

    /// Return the clean display class name with any trailing "_C" Blueprint suffix removed.
    pub fn get_name(&self) -> &str {
        self.class_name
            .strip_suffix("_C")
            .unwrap_or(&self.class_name)
    }

    /// Return the override root path matching UE 6 URigVMHost::GetOverrideRootPath.
    pub const fn get_override_root_path(&self) -> &'static str {
        if self.is_blueprint_independent {
            OVERRIDE_BAG_ROOT_PATH
        } else {
            OVERRIDE_NO_ROOT_PATH
        }
    }

    /// Return the current absolute time in seconds.
    pub const fn absolute_time(&self) -> f32 {
        self.absolute_time
    }

    /// Return the current delta time in seconds.
    pub const fn delta_time(&self) -> f32 {
        self.delta_time
    }

    /// Set delta time and advance absolute time accordingly.
    pub fn set_delta_time(&mut self, delta_time: f32) {
        self.delta_time = delta_time;
        self.absolute_time += delta_time;
    }

    /// Set absolute time, optionally zeroing delta time or deriving delta from the previous time.
    pub fn set_absolute_time(&mut self, absolute_time: f32, set_delta_time_zero: bool) {
        self.delta_time = if set_delta_time_zero {
            0.0
        } else {
            absolute_time - self.absolute_time
        };
        self.absolute_time = absolute_time;
    }

    /// Set both absolute time and delta time explicitly.
    pub fn set_absolute_and_delta_time(&mut self, absolute_time: f32, delta_time: f32) {
        self.absolute_time = absolute_time;
        self.delta_time = delta_time;
    }

    /// Set target frames per second when positive.
    pub fn set_frames_per_second(&mut self, fps: f32) {
        if fps > 0.0 {
            self.frames_per_second = fps;
        }
    }

    /// Return current frames per second derived from delta time or the configured rate.
    pub fn current_frames_per_second(&self) -> f32 {
        if self.delta_time > 1e-6 {
            1.0 / self.delta_time
        } else {
            self.frames_per_second
        }
    }

    /// Return true when this host can execute events.
    pub fn can_execute(&self) -> bool {
        !is_execution_disabled_globally() && !self.supported_events.is_empty()
    }

    /// Return true when this host is marked read-only.
    pub const fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Return true while replaying a rewind debugger trace.
    pub const fn is_playing_rewind_debug_trace(&self) -> bool {
        self.playing_rewind_debug_trace
    }

    /// Begin rewind debugger trace playback.
    pub fn start_playing_rewind_debug_trace(&mut self) {
        self.playing_rewind_debug_trace = true;
    }

    /// Stop rewind debugger trace playback.
    pub fn stop_playing_rewind_debug_trace(&mut self) {
        self.playing_rewind_debug_trace = false;
    }

    /// Request initialization on the next execution pass.
    pub fn request_init(&mut self) {
        self.requires_init_execution = true;
    }

    /// Return true when initialization is pending.
    pub const fn is_init_required(&self) -> bool {
        self.requires_init_execution
    }

    /// Return true when event_name is in the host's supported event list.
    pub fn supports_event(&self, event_name: &str) -> bool {
        self.supported_events.iter().any(|e| e == event_name)
    }

    /// Enqueue a one-shot event to run on the next evaluate_any_thread call.
    pub fn request_run_once_event(&mut self, event_name: impl Into<String>) {
        let name = event_name.into();
        if !self.event_queue_to_run_once.contains(&name) {
            self.event_queue_to_run_once.push(name);
        }
    }

    /// Remove a pending one-shot event if present.
    pub fn remove_run_once_event(&mut self, event_name: &str) -> bool {
        if let Some(pos) = self
            .event_queue_to_run_once
            .iter()
            .position(|e| e == event_name)
        {
            self.event_queue_to_run_once.remove(pos);
            true
        } else {
            false
        }
    }

    /// Execute a single supported event by name.
    pub fn execute(&mut self, event_name: &str) -> bool {
        if !self.can_execute() || !self.supports_event(event_name) {
            return false;
        }
        if self.requires_init_execution {
            self.requires_init_execution = false;
        }
        self.executed_events_log.push(event_name.to_string());
        true
    }

    /// Execute queued one-shot events followed by recurring event queue entries.
    pub fn evaluate_any_thread(&mut self) -> usize {
        if !self.can_execute() {
            return 0;
        }
        let mut ran = 0usize;
        let run_once = std::mem::take(&mut self.event_queue_to_run_once);
        for ev in run_once {
            if self.execute(&ev) {
                ran += 1;
            }
        }
        let recurring = self.event_queue.clone();
        for ev in recurring {
            if self.execute(&ev) {
                ran += 1;
            }
        }
        ran
    }

    /// Return the history of executed event names.
    pub fn executed_events(&self) -> &[String] {
        &self.executed_events_log
    }

    /// Add variables into the host's runtime property bag.
    pub fn add_variables(&mut self, descs: &[FRigVMPropertyDescription]) {
        self.variables.add_properties(descs);
    }

    /// Return all variable names accessible from scripting.
    pub fn get_script_accessible_variables(&self) -> Vec<String> {
        self.variables
            .descriptions()
            .iter()
            .map(|d| d.name.clone())
            .collect()
    }

    /// Return the C++ type string for a named host variable, or empty when absent.
    pub fn get_variable_type(&self, variable_name: &str) -> &str {
        self.variables
            .get_property_index_by_name(variable_name)
            .and_then(|idx| self.variables.descriptions().get(idx))
            .map_or("", |d| d.cpp_type.as_str())
    }

    /// Export a named host variable as text.
    pub fn get_variable_as_string(&self, variable_name: &str) -> String {
        self.variables
            .get_property_index_by_name(variable_name)
            .map_or_else(String::new, |idx| self.variables.get_data_as_string(idx))
    }

    /// Parse and assign a named host variable from text.
    pub fn set_variable_from_string(&mut self, variable_name: &str, value_text: &str) -> bool {
        let Some(idx) = self.variables.get_property_index_by_name(variable_name) else {
            return false;
        };
        self.variables.set_data_from_string(idx, value_text)
    }

    /// Build external variable descriptors for all host variables.
    pub fn get_external_variables(&self) -> Vec<FRigVMExternalVariable> {
        self.variables
            .descriptions()
            .iter()
            .enumerate()
            .map(|(idx, d)| {
                let mut ext = FRigVMExternalVariable::make_from_cpp_type(
                    d.guid,
                    d.name.clone(),
                    &d.cpp_type,
                    d.cpp_type_object.clone(),
                    true,
                    false,
                );
                ext.value = self.variables.get_value(idx).cloned();
                ext
            })
            .collect()
    }
}
