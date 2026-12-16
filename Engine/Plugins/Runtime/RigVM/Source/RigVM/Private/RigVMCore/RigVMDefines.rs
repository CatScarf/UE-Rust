use std::collections::BTreeMap;

/// Active nesting depth counter for a traced RigVM serialization archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMArchiveTrace {
    pub archive_id: u64,
    pub counter: u32,
}

/// Registry of active archive traces keyed by archive identifier.
#[derive(Debug, Default, Clone)]
pub struct FRigVMArchiveTraceRegistry {
    active_traces: BTreeMap<u64, FRigVMArchiveTrace>,
}

impl FRigVMArchiveTraceRegistry {
    /// Create an empty archive trace registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Increment or create the active trace entry for an archive and return its depth.
    pub fn add_ref_trace(&mut self, archive_id: u64) -> u32 {
        let trace = self
            .active_traces
            .entry(archive_id)
            .or_insert(FRigVMArchiveTrace {
                archive_id,
                counter: 0,
            });
        trace.counter += 1;
        trace.counter
    }

    /// Decrement the trace counter for an archive and remove it when the depth reaches zero.
    pub fn dec_ref_trace(&mut self, archive_id: u64) -> Result<u32, String> {
        let Some(trace) = self.active_traces.get_mut(&archive_id) else {
            return Err(format!("Missing archive trace for archive {archive_id}"));
        };
        if trace.counter == 0 {
            return Err(format!("Archive trace underflow for archive {archive_id}"));
        }
        trace.counter -= 1;
        let remaining = trace.counter;
        if remaining == 0 {
            self.active_traces.remove(&archive_id);
        }
        Ok(remaining)
    }

    /// Return the current active trace count.
    pub fn active_count(&self) -> usize {
        self.active_traces.len()
    }
}

/// Scoped serialization offset tracer matching UE 6 FRigVMArchiveTraceBracket.
#[derive(Debug, Clone)]
pub struct FRigVMArchiveTraceBracket {
    pub archive_id: u64,
    pub indentation: usize,
    pub archive_pos: i64,
    pub last_archive_pos: i64,
    pub enabled: bool,
    pub archive_name: String,
    pub archive_white_space: String,
    pub archive_prefix: String,
    pub entries: Vec<String>,
}

impl FRigVMArchiveTraceBracket {
    /// Begin a new archive trace bracket for a persistent saving archive.
    pub fn begin(
        registry: &mut FRigVMArchiveTraceRegistry,
        archive_id: u64,
        archive_name: impl Into<String>,
        archive_pos: i64,
        scope: &str,
        enabled: bool,
    ) -> Self {
        let depth = registry.add_ref_trace(archive_id);
        let indentation = depth.saturating_sub(1) as usize;
        let archive_name = archive_name.into();
        let archive_white_space = Self::white_space(indentation * 2);
        let archive_prefix = format!("  {archive_white_space}{scope}");
        let mut entries = Vec::new();
        if enabled {
            let offset = Self::archive_offset_to_string(archive_pos);
            let entry_size = Self::white_space(14);
            entries.push(format!(
                "{archive_name} {offset}{entry_size} {archive_white_space}{scope}"
            ));
        }
        Self {
            archive_id,
            indentation,
            archive_pos,
            last_archive_pos: archive_pos,
            enabled,
            archive_name,
            archive_white_space,
            archive_prefix,
            entries,
        }
    }

    /// Record a sub-entry delta from the previous archive offset to the current offset.
    pub fn add_entry(&mut self, current_pos: i64, scope: &str) {
        if !self.enabled {
            return;
        }
        self.archive_pos = current_pos;
        let offset = Self::archive_offset_to_string(self.last_archive_pos);
        let entry_size = Self::archive_offset_to_string(self.archive_pos - self.last_archive_pos);
        self.entries.push(format!(
            "{} {},{} {} {}",
            self.archive_name, offset, entry_size, self.archive_prefix, scope
        ));
        std::mem::swap(&mut self.archive_pos, &mut self.last_archive_pos);
    }

    /// Release the archive trace reference owned by this bracket.
    pub fn end(self, registry: &mut FRigVMArchiveTraceRegistry) -> Result<Vec<String>, String> {
        registry.dec_ref_trace(self.archive_id)?;
        Ok(self.entries)
    }

    /// Return a string of ASCII spaces matching UE 6 FRigVMArchiveTraceBracket::WhiteSpace.
    pub fn white_space(count: usize) -> String {
        if count == 0 {
            return String::new();
        }
        " ".repeat(count)
    }

    /// Format a byte offset with dot thousands separators inside brackets.
    pub fn archive_offset_to_string(offset: i64) -> String {
        let offset_str = offset.to_string();
        let width = 11usize.max((offset_str.len() / 3) * 4 + 3);
        let mut out = vec![b' '; width];
        let src = offset_str.as_bytes();
        let mut input = src.len() as isize - 1;
        let mut output = out.len() as isize - 1;
        let mut chars_left = 3;
        while input >= 0 && output >= 0 {
            out[output as usize] = src[input as usize];
            input -= 1;
            output -= 1;
            chars_left -= 1;
            if chars_left == 0 && input >= 0 && output >= 0 {
                out[output as usize] = b'.';
                output -= 1;
                chars_left = 3;
            }
        }
        let body = String::from_utf8_lossy(&out);
        format!("[{body}]")
    }
}
