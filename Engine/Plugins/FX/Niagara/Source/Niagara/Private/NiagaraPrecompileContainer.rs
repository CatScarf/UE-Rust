/// Transient script compilation staging container matching UE `UNiagaraPrecompileContainer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraPrecompileContainer {
    pub scripts: Vec<String>,
    pub system_name: Option<String>,
}

impl UNiagaraPrecompileContainer {
    /// Construct a precompile container bound to an optional owning system name.
    pub fn new(system_name: Option<String>) -> Self {
        Self {
            scripts: Vec::new(),
            system_name,
        }
    }

    /// Append a script path to the precompile batch.
    pub fn add_script(&mut self, script_name: impl Into<String>) {
        self.scripts.push(script_name.into());
    }
}
