use std::collections::BTreeMap;

/// Thread classification recorded by `FNiagaraCrashReporterHandler`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCrashReporterThread {
    Game,
    Render,
    #[default]
    Other,
}

impl ENiagaraCrashReporterThread {
    /// Return UE crash report thread prefix string.
    pub fn as_prefix(self) -> &'static str {
        match self {
            Self::Game => "GameThread",
            Self::Render => "RenderThread",
            Self::Other => "OtherThread",
        }
    }
}

/// Per-thread active scope stack matching UE `FNiagaraCrashReporterHandler::FThreadScopeInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraCrashReporterThreadScopeInfo {
    pub thread: ENiagaraCrashReporterThread,
    pub stack: Vec<String>,
}

/// Thread-keyed Niagara crash reporter state aggregator matching `FNiagaraCrashReporterHandler`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraCrashReporterHandler {
    pub enabled: bool,
    pub null_string: String,
    pub thread_scope_info_stack: BTreeMap<u32, FNiagaraCrashReporterThreadScopeInfo>,
    pub current_info: String,
    pub engine_data_key: &'static str,
}

impl Default for FNiagaraCrashReporterHandler {
    /// Create a disabled crash reporter handler with `"nullptr"` fallback matching UE defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            null_string: "nullptr".to_string(),
            thread_scope_info_stack: BTreeMap::new(),
            current_info: String::new(),
            engine_data_key: "NiagaraCRInfo",
        }
    }
}

impl FNiagaraCrashReporterHandler {
    /// Push a scope tag for `thread_id` and refresh formatted crash context (`PushInfo`).
    pub fn push_info(
        &mut self,
        thread_id: u32,
        thread_type: ENiagaraCrashReporterThread,
        info: Option<&str>,
    ) {
        let tag = info
            .map(ToString::to_string)
            .unwrap_or_else(|| self.null_string.clone());
        let entry = self
            .thread_scope_info_stack
            .entry(thread_id)
            .or_insert_with(|| FNiagaraCrashReporterThreadScopeInfo {
                thread: thread_type,
                stack: Vec::new(),
            });
        entry.stack.push(tag);
        self.update_info();
    }

    /// Pop the most recent scope tag for `thread_id` and refresh formatted crash context (`PopInfo`).
    pub fn pop_info(&mut self, thread_id: u32) {
        if let Some(entry) = self.thread_scope_info_stack.get_mut(&thread_id) {
            entry.stack.pop();
        }
        self.update_info();
    }

    /// Rebuild `NiagaraCRInfo` payload across all threads with non-empty stacks (`UpdateInfo`).
    pub fn update_info(&mut self) {
        self.current_info.clear();
        for (&thread_id, scope_info) in &self.thread_scope_info_stack {
            let Some(last) = scope_info.stack.last() else {
                continue;
            };
            self.current_info.push_str(scope_info.thread.as_prefix());
            self.current_info.push('(');
            self.current_info.push_str(&thread_id.to_string());
            self.current_info.push_str(") ");
            self.current_info.push_str(last);
            self.current_info.push('\n');
        }
    }
}

/// Captures enabled state on scope entry so exit pops only matching scopes (`FNiagaraCrashReporterScope`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraCrashReporterScope {
    pub was_enabled: bool,
    pub thread_id: u32,
}

impl FNiagaraCrashReporterScope {
    /// Enter a crash reporter scope if `handler.enabled` is true.
    pub fn enter(
        handler: &mut FNiagaraCrashReporterHandler,
        thread_id: u32,
        thread_type: ENiagaraCrashReporterThread,
        tag: Option<&str>,
    ) -> Self {
        let was_enabled = handler.enabled;
        if was_enabled {
            handler.push_info(thread_id, thread_type, tag);
        }
        Self {
            was_enabled,
            thread_id,
        }
    }

    /// Exit a previously entered scope if it was active on entry.
    pub fn exit(self, handler: &mut FNiagaraCrashReporterHandler) {
        if self.was_enabled {
            handler.pop_info(self.thread_id);
        }
    }
}
