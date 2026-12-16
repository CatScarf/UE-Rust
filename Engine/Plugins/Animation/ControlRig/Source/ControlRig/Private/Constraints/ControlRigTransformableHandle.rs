use crate::rig_hierarchy_defines::{
    ERigHierarchyNotification, FRigControlModifiedContext, FRigNotificationSubject,
    persistent_name_hash,
};
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use rig_vm::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Constraint handle update event kind matching UE 6 EHandleEvent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EControlHandleEvent {
    LocalTransformUpdated,
    GlobalTransformUpdated,
    UpperDependencyUpdated,
}

/// Evaluation graph flush guard matching UE 6 FControlEvaluationGraphBinding.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FControlEvaluationGraphBinding {
    pub pending_flush: bool,
}

impl FControlEvaluationGraphBinding {
    /// Record whether a constraint update requires flushing the evaluation graph.
    pub fn handle_control_modified(&mut self, context: &FRigControlModifiedContext) {
        if context.constraint_update {
            self.pending_flush = true;
        }
    }
}

/// Minimal control hierarchy view queried by UTransformableControlHandle.
pub trait ITransformableControlRigTarget {
    /// Return true when the control exists in the rig.
    fn has_control(&self, control_name: &str) -> bool;

    /// Return the control's hierarchy index if found.
    fn control_index(&self, control_name: &str) -> Option<usize>;

    /// Return recursive parent control names from nearest parent to root.
    fn control_parent_names(&self, control_name: &str) -> Vec<String>;

    /// Read a control's rig-space global transform.
    fn get_control_global_transform(&self, control_name: &str) -> Option<FTransform>;

    /// Read a control's local transform.
    fn get_control_local_transform(&self, control_name: &str) -> Option<FTransform>;

    /// Write a control's rig-space global transform.
    fn set_control_global_transform(&mut self, control_name: &str, transform: FTransform);

    /// Write a control's local transform.
    fn set_control_local_transform(&mut self, control_name: &str, transform: FTransform);

    /// Return the world transform of the bound component.
    fn component_transform(&self) -> FTransform;

    /// Return true when the rig is an additive control rig.
    fn is_additive(&self) -> bool {
        false
    }
}

/// Transformable constraint handle targeting a ControlRig control matching UE 6 UTransformableControlHandle.
#[derive(Debug, Clone, PartialEq)]
pub struct UTransformableControlHandle {
    pub rig_id: u64,
    pub control_name: String,
    pub cached_transform: FTransform,
    pub notifying: bool,
    pub evaluation_binding: FControlEvaluationGraphBinding,
    pub recorded_events: Vec<(EControlHandleEvent, bool)>,
}

impl Default for UTransformableControlHandle {
    /// Construct an unbound control handle with identity cached transform.
    fn default() -> Self {
        Self {
            rig_id: 0,
            control_name: String::new(),
            cached_transform: FTransform::identity(),
            notifying: false,
            evaluation_binding: FControlEvaluationGraphBinding::default(),
            recorded_events: Vec::new(),
        }
    }
}

impl UTransformableControlHandle {
    /// Construct a handle pointing to a specific rig ID and control name.
    pub fn new(rig_id: u64, control_name: impl Into<String>) -> Self {
        Self {
            rig_id,
            control_name: control_name.into(),
            ..Self::default()
        }
    }

    /// Combine rig ID and control name into a stable hash matching ComputeHash.
    pub fn compute_hash(rig_id: u64, control_name: &str) -> u32 {
        let lo = (rig_id as u32) ^ ((rig_id >> 32) as u32);
        let name_hash = persistent_name_hash(control_name);
        lo.wrapping_mul(31).wrapping_add(name_hash)
    }

    /// Return the handle hash, or 0 when unbound.
    pub fn hash_value(&self) -> u32 {
        if self.rig_id != 0 && !self.control_name.is_empty() {
            Self::compute_hash(self.rig_id, &self.control_name)
        } else {
            0
        }
    }

    /// Return true when the rig ID, control name, and target control are valid.
    pub fn is_valid(&self, target: &dyn ITransformableControlRigTarget) -> bool {
        self.rig_id != 0 && !self.control_name.is_empty() && target.has_control(&self.control_name)
    }

    /// Compute the world-space global transform of the control (`control_global * component`).
    pub fn get_global_transform(&self, target: &dyn ITransformableControlRigTarget) -> FTransform {
        let Some(rig_global) = target.get_control_global_transform(&self.control_name) else {
            return FTransform::identity();
        };
        FRigVMFunctionMathTransformOps::mul(&rig_global, &target.component_transform())
    }

    /// Set the control's world-space global transform converted relative to the bound component.
    pub fn set_global_transform(
        &mut self,
        target: &mut dyn ITransformableControlRigTarget,
        world_transform: &FTransform,
    ) {
        if !self.is_valid(target) {
            return;
        }
        let component = target.component_transform();
        let relative = math_lib::transform_get_relative(world_transform, &component);
        self.cached_transform = relative;
        target.set_control_global_transform(&self.control_name, relative);
    }

    /// Read the control's local transform.
    pub fn get_local_transform(&self, target: &dyn ITransformableControlRigTarget) -> FTransform {
        target
            .get_control_local_transform(&self.control_name)
            .unwrap_or_else(FTransform::identity)
    }

    /// Write the control's local transform.
    pub fn set_local_transform(
        &self,
        target: &mut dyn ITransformableControlRigTarget,
        local_transform: FTransform,
    ) {
        if self.is_valid(target) {
            target.set_control_local_transform(&self.control_name, local_transform);
        }
    }

    /// Update the control name if a hierarchy rename notification renamed this control.
    pub fn on_hierarchy_modified(
        &mut self,
        notification: ERigHierarchyNotification,
        subject: &FRigNotificationSubject,
        previous_name: Option<&str>,
    ) {
        if notification == ERigHierarchyNotification::ElementRenamed
            && let Some(old_name) = previous_name
            && old_name.eq_ignore_ascii_case(&self.control_name)
        {
            self.control_name = subject.element_key.name.clone();
        }
    }

    /// Process a control modification notification matching UE 6 OnControlModified.
    pub fn on_control_modified(
        &mut self,
        modified_rig_id: u64,
        modified_control_name: &str,
        context: &FRigControlModifiedContext,
        is_additive: bool,
        constraint_active: bool,
    ) {
        if self.notifying
            || context.settings_or_shape_change
            || self.control_name.is_empty()
            || modified_rig_id != self.rig_id
        {
            return;
        }
        let is_this_control = modified_control_name.eq_ignore_ascii_case(&self.control_name);
        let event = if context.constraint_update {
            EControlHandleEvent::GlobalTransformUpdated
        } else {
            EControlHandleEvent::LocalTransformUpdated
        };
        if event == EControlHandleEvent::LocalTransformUpdated && !is_this_control {
            return;
        }
        self.notifying = true;
        self.evaluation_binding.handle_control_modified(context);
        if is_this_control {
            self.recorded_events.push((event, false));
        } else if event == EControlHandleEvent::GlobalTransformUpdated {
            let pre_tick = !is_additive && constraint_active;
            self.recorded_events
                .push((EControlHandleEvent::UpperDependencyUpdated, pre_tick));
        }
        self.notifying = false;
    }

    /// Check whether `other` is a direct hierarchy ancestor of this control.
    pub fn has_direct_dependency_with(
        &self,
        other: &Self,
        target: &dyn ITransformableControlRigTarget,
    ) -> bool {
        let other_hash = other.hash_value();
        if other_hash == 0 || other.rig_id != self.rig_id {
            return false;
        }
        target
            .control_parent_names(&self.control_name)
            .iter()
            .any(|parent| Self::compute_hash(self.rig_id, parent) == other_hash)
    }

    /// Check for indirect dependency ordering by common ancestor depth or element index.
    pub fn has_indirect_dependency_with(
        &self,
        other: &Self,
        target: &dyn ITransformableControlRigTarget,
    ) -> bool {
        let other_hash = other.hash_value();
        if other_hash == 0 || other_hash == self.hash_value() || other.rig_id != self.rig_id {
            return false;
        }
        let parents = target.control_parent_names(&self.control_name);
        let other_parents = target.control_parent_names(&other.control_name);
        let mut idx = parents.len();
        let mut other_idx = other_parents.len();
        let mut has_common = false;
        while idx > 0
            && other_idx > 0
            && parents[idx - 1].eq_ignore_ascii_case(&other_parents[other_idx - 1])
        {
            has_common = true;
            idx -= 1;
            other_idx -= 1;
        }
        if has_common && idx != other_idx {
            return other_idx < idx;
        }
        match (
            target.control_index(&other.control_name),
            target.control_index(&self.control_name),
        ) {
            (Some(o), Some(s)) => o < s,
            _ => false,
        }
    }

    /// Return the short UI label for this control handle.
    pub fn label(&self) -> String {
        self.control_name.clone()
    }

    /// Return the full UI label combining rig ID and control name.
    pub fn full_label(&self) -> String {
        format!("ControlRig_{}/{}", self.rig_id, self.control_name)
    }
}
