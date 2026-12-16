use crate::rig_vm_trace_archive::FRigVMTraceArchive;
use std::collections::BTreeMap;

/// Common timing and version header for RigVM trace samples matching FRigVMTraceBaseData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMTraceBaseData {
    pub cycles: u64,
    pub profile_time: f64,
    pub recording_time: f64,
    pub rig_vm_object_version: i32,
}

/// Constant per-host snapshot traced once per session matching FRigVMTraceConstantData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMTraceConstantData {
    pub base: FRigVMTraceBaseData,
    pub host_id: u64,
    pub bound_outer_id: u64,
    pub vm_hash: u32,
    pub byte_code_hash: u32,
    pub literal_memory: FRigVMTraceArchive,
    pub host_constant_data: FRigVMTraceArchive,
}

/// Per-evaluation trace sample matching UE 6 FRigVMTraceExecuteData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMTraceExecuteData {
    pub base: FRigVMTraceBaseData,
    pub absolute_time: f64,
    pub delta_time: f64,
    pub world_id: u64,
    pub host_id: u64,
    pub work_memory: FRigVMTraceArchive,
    pub debug_memory: FRigVMTraceArchive,
    pub external_memory: FRigVMTraceArchive,
    pub entries: String,
    pub visited_instructions: Vec<i32>,
    pub overall_cycles: u64,
    pub instruction_cycles: Vec<u64>,
    pub draw_interface: FRigVMTraceArchive,
    pub host_execute_data: FRigVMTraceArchive,
}

/// RewindDebugger trace session controller matching UE 6 FRigVMTrace.
#[derive(Debug, Default, Clone)]
pub struct FRigVMTrace {
    recording: bool,
    traced_hosts: BTreeMap<u64, FRigVMTraceConstantData>,
    execute_samples: Vec<FRigVMTraceExecuteData>,
}

impl FRigVMTrace {
    /// Construct a stopped RigVM trace controller.
    pub fn new() -> Self {
        Self::default()
    }

    /// Start trace recording and clear stale per-session host caches.
    pub fn recording_started(&mut self) {
        self.recording = true;
        self.traced_hosts.clear();
        self.execute_samples.clear();
    }

    /// Stop trace recording.
    pub fn recording_stopped(&mut self) {
        self.recording = false;
    }

    /// Return true while trace recording is active.
    pub const fn is_recording(&self) -> bool {
        self.recording
    }

    /// Record constant data once per traced host identifier during an active recording.
    pub fn trace_constant_data(&mut self, data: FRigVMTraceConstantData) -> bool {
        if !self.recording {
            return false;
        }
        self.traced_hosts.insert(data.host_id, data);
        true
    }

    /// Record one per-frame execution sample during an active recording.
    pub fn trace_execute_data(&mut self, data: FRigVMTraceExecuteData) -> bool {
        if !self.recording {
            return false;
        }
        self.execute_samples.push(data);
        true
    }

    /// Look up traced constant data for a host identifier.
    pub fn constant_data(&self, host_id: u64) -> Option<&FRigVMTraceConstantData> {
        self.traced_hosts.get(&host_id)
    }

    /// Return all recorded per-frame execution samples.
    pub fn execute_samples(&self) -> &[FRigVMTraceExecuteData] {
        &self.execute_samples
    }
}
