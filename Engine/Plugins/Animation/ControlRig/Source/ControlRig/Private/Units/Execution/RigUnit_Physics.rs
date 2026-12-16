use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_physics::FRigPhysicsSolverID;
use crate::rig_promise::FRigPromiseGuid;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Spawns a physics solver entry during Construction matching UE 6 FRigUnit_HierarchyAddPhysicsSolver.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitHierarchyAddPhysicsSolver {
    pub name: String,
    pub solver_id: FRigPhysicsSolverID,
}

impl FRigUnit for FRigUnitHierarchyAddPhysicsSolver {
    /// Assign a deterministic solver ID from `name`.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        if !self.solver_id.is_valid() {
            let h = crate::rig_hierarchy_defines::persistent_name_hash(&self.name);
            self.solver_id = FRigPhysicsSolverID::new(FRigPromiseGuid {
                a: h,
                b: h.wrapping_mul(31),
                c: 1,
                d: 1,
            });
        }
    }
}

/// Associates a hierarchy element with a physics solver matching UE 6 FRigUnit_HierarchyAddPhysicsJoint.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitHierarchyAddPhysicsJoint {
    pub parent: FRigElementKey,
    pub name: String,
    pub solver_id: FRigPhysicsSolverID,
    pub item: FRigElementKey,
}

impl FRigUnit for FRigUnitHierarchyAddPhysicsJoint {
    /// Record the created physics element key under `item`.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        self.item = FRigElementKey::new(
            self.name.clone(),
            crate::rig_hierarchy_defines::ERigElementType::Physics,
        );
    }
}
