use std::collections::BTreeMap;

/// Hierarchical scope timing counter table matching UE 6 FControlRigStats.
#[derive(Debug, Default, Clone)]
pub struct FControlRigProfilingStats {
    pub enabled: bool,
    stack: Vec<String>,
    counters: BTreeMap<String, f64>,
}

impl FControlRigProfilingStats {
    /// Reset active call stack and accumulated timing counters.
    pub fn clear(&mut self) {
        self.stack.clear();
        self.counters.clear();
    }

    /// Push a profiling scope and return the qualified dotted counter path.
    pub fn retain_counter(&mut self, key: &str) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let path = if let Some(parent) = self.stack.last() {
            format!("{parent}.{key}")
        } else {
            key.to_string()
        };
        self.stack.push(path.clone());
        self.counters.entry(path.clone()).or_insert(0.0);
        Some(path)
    }

    /// Accumulate elapsed seconds into an active counter path.
    pub fn record_seconds(&mut self, path: &str, seconds: f64) {
        if self.enabled {
            *self.counters.entry(path.to_string()).or_insert(0.0) += seconds;
        }
    }

    /// Pop the innermost profiling scope.
    pub fn release_counter(&mut self) {
        if self.enabled {
            self.stack.pop();
        }
    }

    /// Format counters sorted descending by total milliseconds matching FControlRigStats::Dump.
    pub fn dump_lines(&self) -> Vec<String> {
        let mut items: Vec<(&String, f64)> = self.counters.iter().map(|(k, &v)| (k, v)).collect();
        items.sort_by(|a, b| b.1.total_cmp(&a.1));
        items
            .into_iter()
            .map(|(name, sec)| {
                if sec > 1.0e-8 {
                    format!("{:08.3} ms - {name}", sec * 1000.0)
                } else {
                    name.clone()
                }
            })
            .collect()
    }
}
