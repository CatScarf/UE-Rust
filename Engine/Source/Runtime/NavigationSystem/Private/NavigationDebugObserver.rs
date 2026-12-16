use crate::navigation_system_types::FNavBox;

/// Diagnostic snapshot emitted by UNavigationDebugObserver matching UE 6 NavigationDebugObserver.cpp.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavigationDebugRecord {
    pub timestamp: f64,
    pub category: String,
    pub bounds: FNavBox,
    pub message: String,
}

/// Observer collecting navigation rebuild and octree diagnostics matching UE 6 NavigationDebugObserver.
#[derive(Debug, Default, Clone)]
pub struct FNavigationDebugObserver {
    pub enabled: bool,
    pub records: Vec<FNavigationDebugRecord>,
    pub max_records: usize,
}

impl FNavigationDebugObserver {
    /// Construct a debug observer with bounded history capacity.
    pub fn with_capacity(max_records: usize) -> Self {
        Self {
            enabled: true,
            records: Vec::new(),
            max_records: max_records.max(1),
        }
    }

    /// Append a diagnostic record when observation is enabled.
    pub fn record(&mut self, timestamp: f64, category: &str, bounds: FNavBox, message: &str) {
        if !self.enabled {
            return;
        }
        if self.max_records > 0 && self.records.len() >= self.max_records {
            self.records.remove(0);
        }
        self.records.push(FNavigationDebugRecord {
            timestamp,
            category: category.to_string(),
            bounds,
            message: message.to_string(),
        });
    }
}
