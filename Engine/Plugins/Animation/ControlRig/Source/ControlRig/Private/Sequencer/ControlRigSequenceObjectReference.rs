use crate::control_rig_asset_reference::FControlRigAssetStrongReference;

/// External reference to a ControlRig object inside a level sequence matching UE 6 FControlRigSequenceObjectReference.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigSequenceObjectReference {
    pub control_rig_asset_reference: FControlRigAssetStrongReference,
}

impl FControlRigSequenceObjectReference {
    /// Create a sequence object reference wrapping `asset_ref`.
    pub fn create(asset_ref: FControlRigAssetStrongReference) -> Self {
        Self {
            control_rig_asset_reference: asset_ref,
        }
    }

    /// Return true when the referenced ControlRig asset is valid.
    pub fn is_valid(&self) -> bool {
        self.control_rig_asset_reference.is_valid()
    }
}

/// Array wrapper of sequence object references matching UE 6 FControlRigSequenceObjectReferences.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigSequenceObjectReferences {
    pub array: Vec<FControlRigSequenceObjectReference>,
}

/// Binding-ID-to-references lookup map matching UE 6 FControlRigSequenceObjectReferenceMap.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigSequenceObjectReferenceMap {
    binding_ids: Vec<[u32; 4]>,
    references: Vec<FControlRigSequenceObjectReferences>,
}

impl FControlRigSequenceObjectReferenceMap {
    /// Return true when `object_id` has an active binding entry.
    pub fn has_binding(&self, object_id: [u32; 4]) -> bool {
        self.binding_ids.contains(&object_id)
    }

    /// Remove the binding associated with `object_id`, if present.
    pub fn remove_binding(&mut self, object_id: [u32; 4]) -> bool {
        let Some(idx) = self.binding_ids.iter().position(|&id| id == object_id) else {
            return false;
        };
        self.binding_ids.remove(idx);
        self.references.remove(idx);
        true
    }

    /// Add `object_reference` under `object_id`, creating the binding slot if needed.
    pub fn create_binding(
        &mut self,
        object_id: [u32; 4],
        object_reference: FControlRigSequenceObjectReference,
    ) {
        if let Some(idx) = self.binding_ids.iter().position(|&id| id == object_id) {
            self.references[idx].array.push(object_reference);
        } else {
            self.binding_ids.push(object_id);
            self.references.push(FControlRigSequenceObjectReferences {
                array: vec![object_reference],
            });
        }
    }

    /// Return all references bound to `object_id`.
    pub fn references_for(&self, object_id: [u32; 4]) -> &[FControlRigSequenceObjectReference] {
        match self.binding_ids.iter().position(|&id| id == object_id) {
            Some(idx) => &self.references[idx].array,
            None => &[],
        }
    }
}
