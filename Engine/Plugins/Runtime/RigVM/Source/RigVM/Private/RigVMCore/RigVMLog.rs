use std::collections::{BTreeMap, HashSet};

/// Message severity levels matching UE 6 EMessageSeverity::Type ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ERigVMLogSeverity {
    Error = 1,
    PerformanceWarning = 2,
    Warning = 3,
    Info = 4,
}

/// Reporting policy passed to FRigVMLog::report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMLogSettings {
    pub severity: ERigVMLogSeverity,
    pub log_once: bool,
}

impl FRigVMLogSettings {
    /// Create log settings with severity and optional deduplication.
    pub const fn new(severity: ERigVMLogSeverity, log_once: bool) -> Self {
        Self { severity, log_once }
    }
}

/// Single diagnostic entry recorded during RigVM execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMLogEntry {
    pub severity: ERigVMLogSeverity,
    pub function_name: String,
    pub instruction_index: i32,
    pub message: String,
    pub log_once: bool,
    pub reported: bool,
}

impl FRigVMLogEntry {
    /// Create a new unreported log entry.
    pub fn new(
        severity: ERigVMLogSeverity,
        function_name: impl Into<String>,
        instruction_index: i32,
        message: impl Into<String>,
        log_once: bool,
    ) -> Self {
        Self {
            severity,
            function_name: function_name.into(),
            instruction_index,
            message: message.into(),
            log_once,
            reported: false,
        }
    }
}

/// Per-execution diagnostic collector matching UE 6 FRigVMLog.
#[derive(Debug, Default, Clone)]
pub struct FRigVMLog {
    pub entries: Vec<FRigVMLogEntry>,
    pub known_messages: HashSet<String>,
}

impl FRigVMLog {
    /// Create an empty RigVM diagnostic log.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all recorded entries and deduplication keys.
    pub fn reset(&mut self) {
        self.entries.clear();
        self.known_messages.clear();
    }

    /// Record a diagnostic entry, skipping duplicates when log_once is enabled.
    pub fn report(
        &mut self,
        settings: FRigVMLogSettings,
        function_name: &str,
        instruction_index: i32,
        message: &str,
    ) {
        if !message.is_empty() && settings.log_once && self.known_messages.contains(message) {
            return;
        }
        self.entries.push(FRigVMLogEntry::new(
            settings.severity,
            function_name,
            instruction_index,
            message,
            settings.log_once,
        ));
        if settings.log_once {
            self.known_messages.insert(message.to_string());
        }
    }

    /// Return entries matching the requested severity and optionally higher severities.
    pub fn get_entries(
        &self,
        severity: ERigVMLogSeverity,
        include_higher_severity: bool,
    ) -> Vec<FRigVMLogEntry> {
        self.entries
            .iter()
            .filter(|entry| {
                if include_higher_severity {
                    entry.severity <= severity
                } else {
                    entry.severity == severity
                }
            })
            .cloned()
            .collect()
    }

    /// Keep the latest entry per instruction and severity bucket while preserving unreported loops.
    pub fn remove_redundant_entries(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let old_entries = std::mem::take(&mut self.entries);
        let mut entries_per_instruction: BTreeMap<i32, [Option<usize>; 3]> = BTreeMap::new();
        let mut kept_indices: Vec<usize> = Vec::new();

        for (entry_index, old_entry) in old_entries.iter().enumerate() {
            if old_entry.instruction_index < 0 || (!old_entry.log_once && !old_entry.reported) {
                kept_indices.push(entry_index);
                continue;
            }
            let severity_bucket = match old_entry.severity {
                ERigVMLogSeverity::Error => 2,
                ERigVMLogSeverity::Warning => 1,
                ERigVMLogSeverity::PerformanceWarning | ERigVMLogSeverity::Info => 0,
            };
            let slots = entries_per_instruction
                .entry(old_entry.instruction_index)
                .or_insert([None, None, None]);
            slots[severity_bucket] = Some(entry_index);
        }

        for slots in entries_per_instruction.values() {
            for slot in slots.iter().flatten() {
                kept_indices.push(*slot);
            }
        }
        kept_indices.sort_unstable();

        let mut moved: Vec<Option<FRigVMLogEntry>> = old_entries.into_iter().map(Some).collect();
        self.entries.reserve(kept_indices.len());
        for idx in kept_indices {
            if let Some(entry) = moved[idx].take() {
                self.entries.push(entry);
            }
        }
    }

    /// Clear reported flags on all entries so they are forwarded on the next pass.
    pub fn clear_reported_flags(&mut self) {
        for entry in &mut self.entries {
            entry.reported = false;
        }
    }
}
