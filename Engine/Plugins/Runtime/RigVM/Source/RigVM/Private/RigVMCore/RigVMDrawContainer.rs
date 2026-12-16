use crate::rig_vm_draw_instruction::FRigVMDrawInstruction;

/// Collection of RigVM debug draw instructions matching UE 6 FRigVMDrawContainer.
#[derive(Debug, Default, Clone)]
pub struct FRigVMDrawContainer {
    pub instructions: Vec<FRigVMDrawInstruction>,
}

impl FRigVMDrawContainer {
    /// Construct an empty draw container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the number of recorded draw instructions.
    pub fn len(&self) -> usize {
        self.instructions.len()
    }

    /// Return true when no draw instructions are stored.
    pub fn is_empty(&self) -> bool {
        self.instructions.is_empty()
    }

    /// Find the index of the first draw instruction matching a name.
    pub fn get_index(&self, name: &str) -> Option<usize> {
        self.instructions.iter().position(|inst| inst.name == name)
    }

    /// Clear all stored draw instructions.
    pub fn reset(&mut self) {
        self.instructions.clear();
    }
}
