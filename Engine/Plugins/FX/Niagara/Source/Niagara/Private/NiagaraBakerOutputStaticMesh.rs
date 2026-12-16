use crate::niagara_baker_output::UNiagaraBakerOutput;

/// Static mesh baker output matching UE `UNiagaraBakerOutputStaticMesh`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraBakerOutputStaticMesh {
    pub base: UNiagaraBakerOutput,
    pub name_number: i32,
}

impl UNiagaraBakerOutputStaticMesh {
    /// Compare base baker output identity matching `UNiagaraBakerOutputStaticMesh::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.base.output_name == other.base.output_name
    }

    /// Generate default output name `"StaticMesh_<num>"` (`MakeOutputName`).
    pub fn make_output_name(&self) -> String {
        format!("StaticMesh_{}", self.name_number)
    }
}
