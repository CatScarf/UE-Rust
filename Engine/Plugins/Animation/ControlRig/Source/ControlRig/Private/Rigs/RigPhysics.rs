use crate::rig_hierarchy_defines::FRigComponentKey;
use crate::rig_promise::FRigPromiseGuid;

/// Base struct for legacy physics simulation references matching UE 6 FRigPhysicsSimulationBase.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigPhysicsSimulationBase {
    pub simulation_type: String,
    pub physics_solver_component_key: FRigComponentKey,
}

/// Legacy physics solver identifier wrapping a GUID matching UE 6 FRigPhysicsSolverID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigPhysicsSolverID {
    pub guid: FRigPromiseGuid,
}

impl FRigPhysicsSolverID {
    /// Construct a solver ID from a 128-bit GUID.
    pub const fn new(guid: FRigPromiseGuid) -> Self {
        Self { guid }
    }

    /// Return true when the underlying GUID is non-zero.
    pub const fn is_valid(&self) -> bool {
        self.guid.is_valid()
    }

    /// Format the solver ID as an uppercase hex GUID string.
    pub fn to_id_string(&self) -> String {
        self.guid.to_hex_string()
    }
}

/// Legacy physics solver descriptor matching UE 6 FRigPhysicsSolverDescription.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigPhysicsSolverDescription {
    pub id: FRigPhysicsSolverID,
    pub name: String,
}
