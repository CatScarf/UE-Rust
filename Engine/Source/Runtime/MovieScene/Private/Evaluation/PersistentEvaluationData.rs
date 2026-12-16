use std::collections::HashMap;

/// Persistent cross-frame section/track state bag matching UE 6 FPersistentEvaluationData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FPersistentEvaluationData {
    pub section_data: HashMap<u64, Vec<f64>>,
    pub track_data: HashMap<u64, Vec<f64>>,
}

impl FPersistentEvaluationData {
    /// Read or initialize persistent numeric state vector for `section_key`.
    pub fn get_or_add_section_data(&mut self, section_key: u64) -> &mut Vec<f64> {
        self.section_data.entry(section_key).or_default()
    }

    /// Clear all persistent section and track entries.
    pub fn reset(&mut self) {
        self.section_data.clear();
        self.track_data.clear();
    }
}
