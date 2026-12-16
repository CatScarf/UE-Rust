/// Undoable command interface matching UE 6 UE::ControlRig::FControlRigCommandChange.
pub trait IControlRigCommandChange {
    /// Apply (redo) this command change to the target state.
    fn apply(&mut self, target: &mut dyn std::any::Any);

    /// Revert (undo) this command change on the target state.
    fn revert(&mut self, target: &mut dyn std::any::Any);

    /// Return the human-readable command name.
    fn to_command_string(&self) -> String {
        "ControlRigCommand".to_string()
    }
}

/// Recorded undo transaction entry storing a command change and description.
pub struct FControlRigUndoEntry {
    pub description: String,
    pub change: Box<dyn IControlRigCommandChange>,
}

/// In-memory undo/redo transaction buffer backing FControlRigCommandChange::StoreUndo.
#[derive(Default)]
pub struct FControlRigUndoStack {
    undo_entries: Vec<FControlRigUndoEntry>,
    redo_entries: Vec<FControlRigUndoEntry>,
}

impl FControlRigUndoStack {
    /// Store a command change onto the undo stack, clearing redo history.
    pub fn store_undo(
        &mut self,
        change: Box<dyn IControlRigCommandChange>,
        description: impl Into<String>,
    ) {
        self.redo_entries.clear();
        self.undo_entries.push(FControlRigUndoEntry {
            description: description.into(),
            change,
        });
    }

    /// Revert the most recent change on `target` and move it to the redo stack.
    pub fn undo(&mut self, target: &mut dyn std::any::Any) -> bool {
        let Some(mut entry) = self.undo_entries.pop() else {
            return false;
        };
        entry.change.revert(target);
        self.redo_entries.push(entry);
        true
    }

    /// Re-apply the most recently undone change on `target`.
    pub fn redo(&mut self, target: &mut dyn std::any::Any) -> bool {
        let Some(mut entry) = self.redo_entries.pop() else {
            return false;
        };
        entry.change.apply(target);
        self.undo_entries.push(entry);
        true
    }

    /// Return the number of pending undo entries.
    pub fn undo_count(&self) -> usize {
        self.undo_entries.len()
    }

    /// Return the number of pending redo entries.
    pub fn redo_count(&self) -> usize {
        self.redo_entries.len()
    }
}
