/// Visual logger timeline extension for AIModule debug entries matching UE 6 FVisualLoggerExtension.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FAIVisualLoggerExtension {
    pub enabled: bool,
    pub logged_entries: Vec<String>,
}

impl FAIVisualLoggerExtension {
    /// Record a formatted visual-log line when enabled.
    pub fn log_entry(&mut self, entry: impl Into<String>) {
        if self.enabled {
            self.logged_entries.push(entry.into());
        }
    }
}
