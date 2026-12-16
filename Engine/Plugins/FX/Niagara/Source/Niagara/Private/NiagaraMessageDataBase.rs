use std::collections::BTreeMap;

/// Base diagnostic message payload matching UE `UNiagaraMessageDataBase`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraMessageDataBase {
    pub class_name: String,
    pub properties: BTreeMap<String, String>,
    pub allow_dismissal: bool,
}

impl UNiagaraMessageDataBase {
    /// Perform class + deep property equality matching `UNiagaraMessageDataBase::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.class_name == other.class_name && self.properties == other.properties
    }
}
