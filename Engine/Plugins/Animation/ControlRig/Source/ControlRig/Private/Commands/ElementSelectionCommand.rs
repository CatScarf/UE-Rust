use crate::control_rig_command_change::IControlRigCommandChange;
use crate::rig_hierarchy_defines::FRigHierarchyKey;
use std::collections::BTreeSet;

/// Single hierarchy element selection delta matching UE 6 FElementSelectionData.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FElementSelectionData {
    pub key: FRigHierarchyKey,
    pub select: bool,
}

impl FElementSelectionData {
    /// Create a selection delta for one hierarchy key.
    pub fn new(key: FRigHierarchyKey, select: bool) -> Self {
        Self { key, select }
    }
}

/// Selection state target updated by FElementSelectionCommand apply/revert.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigHierarchySelectionState {
    pub selected: BTreeSet<FRigHierarchyKey>,
}

impl FRigHierarchySelectionState {
    /// Select or deselect a hierarchy key without clearing existing selection.
    pub fn select_hierarchy_key(&mut self, key: &FRigHierarchyKey, select: bool) {
        if select {
            self.selected.insert(key.clone());
        } else {
            self.selected.remove(key);
        }
    }

    /// Return true when the hierarchy key is currently selected.
    pub fn is_selected(&self, key: &FRigHierarchyKey) -> bool {
        self.selected.contains(key)
    }
}

/// Undoable hierarchy selection command matching UE 6 FElementSelectionCommand.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FElementSelectionCommand {
    pub changes: Vec<FElementSelectionData>,
}

impl FElementSelectionCommand {
    /// Construct a selection command from a batch of selection changes.
    pub fn new(changes: Vec<FElementSelectionData>) -> Self {
        Self { changes }
    }

    /// Construct a selection command for a single element key change.
    pub fn single(data: FElementSelectionData) -> Self {
        Self {
            changes: vec![data],
        }
    }

    /// Apply selection changes directly to a selection state with a state converter.
    pub fn combine_data(&self, state: &mut FRigHierarchySelectionState, invert: bool) {
        for change in &self.changes {
            let selected = if invert {
                !change.select
            } else {
                change.select
            };
            state.select_hierarchy_key(&change.key, selected);
        }
    }
}

impl IControlRigCommandChange for FElementSelectionCommand {
    /// Apply (redo) selection changes onto a FRigHierarchySelectionState target.
    fn apply(&mut self, target: &mut dyn std::any::Any) {
        if let Some(state) = target.downcast_mut::<FRigHierarchySelectionState>() {
            self.combine_data(state, false);
        }
    }

    /// Revert (undo) selection changes onto a FRigHierarchySelectionState target.
    fn revert(&mut self, target: &mut dyn std::any::Any) {
        if let Some(state) = target.downcast_mut::<FRigHierarchySelectionState>() {
            self.combine_data(state, true);
        }
    }

    /// Return the command display name.
    fn to_command_string(&self) -> String {
        "ElementSelectionCommand".to_string()
    }
}
