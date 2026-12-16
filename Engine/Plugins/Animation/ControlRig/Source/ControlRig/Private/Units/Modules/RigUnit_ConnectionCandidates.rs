use crate::rig_hierarchy_defines::{ERigElementResolveState, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Retrieve the active connector and candidate list during a Connector event matching UE 6 FRigUnit_GetCandidates.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitGetCandidates {
    pub connector: FRigElementKey,
    pub candidates: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitGetCandidates {
    /// Populate `connector` and `candidates` from `context.unit_context.connection_resolve`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let resolve = &context.unit_context.connection_resolve;
        self.connector = resolve.connector.clone();
        self.candidates = resolve.matches.iter().map(|m| m.key.clone()).collect();
    }
}

/// Exclude specific candidate elements during a Connector event matching UE 6 FRigUnit_DiscardMatches.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitDiscardMatches {
    pub excluded: Vec<FRigElementKey>,
    pub message: String,
}

impl FRigUnit for FRigUnitDiscardMatches {
    /// Move any candidate matching `excluded` out of `matches` into `excluded` with `message`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let excluded = &self.excluded;
        let msg = &self.message;
        context
            .unit_context
            .connection_resolve
            .filter_matches(|candidate| {
                if excluded.contains(&candidate.key) {
                    candidate.state = ERigElementResolveState::InvalidTarget;
                    candidate.message = msg.clone();
                }
            });
    }
}

/// Promote a single candidate to `DefaultTarget` during a Connector event matching UE 6 FRigUnit_SetDefaultMatch.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitSetDefaultMatch {
    pub default_key: FRigElementKey,
}

impl FRigUnit for FRigUnitSetDefaultMatch {
    /// Mark `default_key` as `DefaultTarget` and demote previous default targets.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        for m in &mut context.unit_context.connection_resolve.matches {
            if m.key == self.default_key {
                m.state = ERigElementResolveState::DefaultTarget;
            } else if m.state == ERigElementResolveState::DefaultTarget {
                m.state = ERigElementResolveState::PossibleTarget;
            }
        }
    }
}

/// Promote an array of candidates to `DefaultTarget` matching UE 6 FRigUnit_SetDefaultMatchArray.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitSetDefaultMatchArray {
    pub default_keys: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitSetDefaultMatchArray {
    /// Mark every key in `default_keys` as `DefaultTarget`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        for m in &mut context.unit_context.connection_resolve.matches {
            if self.default_keys.contains(&m.key) {
                m.state = ERigElementResolveState::DefaultTarget;
            } else if m.state == ERigElementResolveState::DefaultTarget {
                m.state = ERigElementResolveState::PossibleTarget;
            }
        }
    }
}
