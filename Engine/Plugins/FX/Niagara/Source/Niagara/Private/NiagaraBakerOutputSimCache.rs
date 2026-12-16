use crate::niagara_baker_output::UNiagaraBakerOutput;

/// SimCache baker output matching UE `UNiagaraBakerOutputSimCache`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraBakerOutputSimCache {
    pub base: UNiagaraBakerOutput,
    pub name_number: i32,
}

impl UNiagaraBakerOutputSimCache {
    /// Compare base baker output identity matching `UNiagaraBakerOutputSimCache::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.base.output_name == other.base.output_name
    }

    /// Generate default output name `"SimCache_<num>"` (`MakeOutputName`).
    pub fn make_output_name(&self) -> String {
        format!("SimCache_{}", self.name_number)
    }
}
