use crate::ai_interfaces::IGenericTeamAgentInterface;
use crate::ai_types::{FAIMoveRequest, FAIRequestID, FGenericTeamId};
use crate::brain_component::UBrainComponent;
use crate::{EPathFollowingResult, UPathFollowingComponent};
use ue_core::transform::FVector;

/// Outcome of a move request issued to AAIController matching UE 6 EPathFollowingRequestResult.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EPathFollowingRequestResult {
    #[default]
    Failed = 0,
    AlreadyAtGoal = 1,
    RequestSuccessful = 2,
}

/// Focus target priority slot matching UE 6 FFocusKnowledge::FFocusItem.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FFocusItem {
    pub actor_id: Option<u64>,
    pub position: Option<FVector>,
}

/// Core AI controller managing pawn possession, focus stack, team ID, brain, and path following matching UE 6 AAIController.
#[derive(Default)]
pub struct AAIController {
    pub controller_id: u64,
    pub possessed_pawn_id: Option<u64>,
    pub path_following_component: UPathFollowingComponent,
    pub brain_component: UBrainComponent,
    pub team_id: FGenericTeamId,
    pub start_ai_logic_on_possess: bool,
    pub stop_ai_logic_on_unpossess: bool,
    pub skip_extra_los_checks: bool,
    pub set_control_rotation_from_pawn_orientation: bool,
    pub allow_strafe: bool,
    pub focus_stack: Vec<FFocusItem>,
    pub next_request_id: u32,
}

impl AAIController {
    /// Construct an AI controller with UE 6 default flags.
    pub fn new(controller_id: u64) -> Self {
        Self {
            controller_id,
            possessed_pawn_id: None,
            path_following_component: UPathFollowingComponent::default(),
            brain_component: UBrainComponent::default(),
            team_id: FGenericTeamId::NO_TEAM,
            start_ai_logic_on_possess: false,
            stop_ai_logic_on_unpossess: true,
            skip_extra_los_checks: true,
            set_control_rotation_from_pawn_orientation: true,
            allow_strafe: false,
            focus_stack: Vec::new(),
            next_request_id: 1,
        }
    }

    /// Possess `pawn_id` and optionally start brain logic.
    pub fn possess(&mut self, pawn_id: u64) {
        self.possessed_pawn_id = Some(pawn_id);
        if self.start_ai_logic_on_possess {
            self.brain_component.start_logic();
        }
    }

    /// Release the currently possessed pawn, stopping movement and optionally stopping brain logic.
    pub fn unpossess(&mut self) {
        self.stop_movement();
        if self.stop_ai_logic_on_unpossess {
            self.brain_component.stop_logic("UnPossess");
        }
        self.possessed_pawn_id = None;
    }

    /// Issue a movement request to `path_following_component`, returning `(result, request_id)`.
    pub fn move_to(
        &mut self,
        request: &FAIMoveRequest,
    ) -> (EPathFollowingRequestResult, FAIRequestID) {
        if !request.is_valid() {
            return (EPathFollowingRequestResult::Failed, FAIRequestID::INVALID);
        }
        if self
            .path_following_component
            .request(request.goal_location)
            .is_err()
        {
            return (EPathFollowingRequestResult::Failed, FAIRequestID::INVALID);
        }
        let id = FAIRequestID(self.next_request_id);
        self.next_request_id = self.next_request_id.wrapping_add(1).max(1);
        (EPathFollowingRequestResult::RequestSuccessful, id)
    }

    /// Abort any active movement request.
    pub fn stop_movement(&mut self) {
        self.path_following_component.abort();
    }

    /// Return current path-following status.
    pub fn get_move_status(&self) -> EPathFollowingResult {
        self.path_following_component.result
    }

    /// Set focal point at `priority` level in the focus stack.
    pub fn set_focal_point(&mut self, position: FVector, priority: usize) {
        if self.focus_stack.len() <= priority {
            self.focus_stack.resize(priority + 1, FFocusItem::default());
        }
        self.focus_stack[priority] = FFocusItem {
            actor_id: None,
            position: Some(position),
        };
    }

    /// Clear focal target at `priority` level.
    pub fn clear_focus(&mut self, priority: usize) {
        if let Some(slot) = self.focus_stack.get_mut(priority) {
            *slot = FFocusItem::default();
        }
    }

    /// Return the highest-priority valid focal position, if any.
    pub fn get_focal_point(&self) -> Option<FVector> {
        self.focus_stack.iter().rev().find_map(|item| item.position)
    }
}

impl IGenericTeamAgentInterface for AAIController {
    /// Set this controller's team ID.
    fn set_generic_team_id(&mut self, team_id: FGenericTeamId) {
        self.team_id = team_id;
    }

    /// Get this controller's team ID.
    fn get_generic_team_id(&self) -> FGenericTeamId {
        self.team_id
    }
}
