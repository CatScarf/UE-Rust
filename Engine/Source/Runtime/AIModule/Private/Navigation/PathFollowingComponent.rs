#[path = "../AIConfig.rs"]
pub mod ai_config;
#[path = "../AIController.rs"]
pub mod ai_controller;
#[path = "../AIHelpers.rs"]
pub mod ai_helpers;
#[path = "../AIInterfaces.rs"]
pub mod ai_interfaces;
#[path = "../AIModule.rs"]
pub mod ai_module;
#[path = "../Perception/AIPerceivableInterface.rs"]
pub mod ai_perceivable_interface;
#[path = "../Perception/AIPerceptionComponent.rs"]
pub mod ai_perception_component;
#[path = "../Perception/AIPerceptionListenerInterface.rs"]
pub mod ai_perception_listener_interface;
#[path = "../Perception/AIPerceptionObserverInterface.rs"]
pub mod ai_perception_observer_interface;
#[path = "../Perception/AIPerceptionSpatialRegionInterface.rs"]
pub mod ai_perception_spatial_region_interface;
#[path = "../Perception/AIPerceptionSpatialRegistry.rs"]
pub mod ai_perception_spatial_registry;
#[path = "../Perception/AIPerceptionStimuliSourceComponent.rs"]
pub mod ai_perception_stimuli_source_component;
#[path = "../Perception/AIPerceptionSystem.rs"]
pub mod ai_perception_system;
#[path = "../Perception/AIPerceptionTypes.rs"]
pub mod ai_perception_types;
#[path = "../AIResources.rs"]
pub mod ai_resources;
#[path = "../Perception/AISense.rs"]
pub mod ai_sense;
#[path = "../Perception/AISense_Blueprint.rs"]
pub mod ai_sense_blueprint;
#[path = "../Perception/AISenseConfig_Damage.rs"]
pub mod ai_sense_config_damage;
#[path = "../Perception/AISense_Damage.rs"]
pub mod ai_sense_damage;
#[path = "../Perception/AISenseEvent.rs"]
pub mod ai_sense_event;
#[path = "../Perception/AISense_Hearing.rs"]
pub mod ai_sense_hearing;
#[path = "../Perception/AISense_Prediction.rs"]
pub mod ai_sense_prediction;
#[path = "../Perception/AISense_Sight.rs"]
pub mod ai_sense_sight;
#[path = "../Perception/AISense_Team.rs"]
pub mod ai_sense_team;
#[path = "../Perception/AISense_Touch.rs"]
pub mod ai_sense_touch;
#[path = "../Perception/AISightTargetInterface.rs"]
pub mod ai_sight_target_interface;
#[path = "../AISubsystem.rs"]
pub mod ai_subsystem;
#[path = "../AISystem.rs"]
pub mod ai_system;
#[path = "../AISystemExec.rs"]
pub mod ai_system_exec;
#[path = "../AITypes.rs"]
pub mod ai_types;
#[path = "../BehaviorTree/BehaviorTree.rs"]
pub mod behavior_tree;
#[path = "../BehaviorTree/BehaviorTreeComponent.rs"]
pub mod behavior_tree_component;
#[path = "../BehaviorTree/BehaviorTreeDelegates.rs"]
pub mod behavior_tree_delegates;
#[path = "../BehaviorTree/BehaviorTreeManager.rs"]
pub mod behavior_tree_manager;
#[path = "../BehaviorTree/BehaviorTreeTypes.rs"]
pub mod behavior_tree_types;
#[path = "../BehaviorTree/BlackboardAssetProvider.rs"]
pub mod blackboard_asset_provider;
#[path = "../BehaviorTree/BlackboardComponent.rs"]
pub mod blackboard_component;
#[path = "../BehaviorTree/BlackboardData.rs"]
pub mod blackboard_data;
#[path = "../BehaviorTree/Blackboard/BlackboardKey.rs"]
pub mod blackboard_key;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType.rs"]
pub mod blackboard_key_type;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Bool.rs"]
pub mod blackboard_key_type_bool;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Class.rs"]
pub mod blackboard_key_type_class;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Enum.rs"]
pub mod blackboard_key_type_enum;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Float.rs"]
pub mod blackboard_key_type_float;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Int.rs"]
pub mod blackboard_key_type_int;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Name.rs"]
pub mod blackboard_key_type_name;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_NativeEnum.rs"]
pub mod blackboard_key_type_native_enum;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Object.rs"]
pub mod blackboard_key_type_object;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Rotator.rs"]
pub mod blackboard_key_type_rotator;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_String.rs"]
pub mod blackboard_key_type_string;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Struct.rs"]
pub mod blackboard_key_type_struct;
#[path = "../BehaviorTree/Blackboard/BlackboardKeyType_Vector.rs"]
pub mod blackboard_key_type_vector;
#[path = "../Blueprint/AIBlueprintHelperLibrary.rs"]
pub mod blueprint_ai_blueprint_helper_library;
#[path = "../BehaviorTree/BlueprintNodeHelpers.rs"]
pub mod blueprint_node_helpers;
#[path = "../BrainComponent.rs"]
pub mod brain_component;
#[path = "../BehaviorTree/BTAuxiliaryNode.rs"]
pub mod bt_auxiliary_node;
#[path = "../BehaviorTree/BTCompositeNode.rs"]
pub mod bt_composite_node;
#[path = "../BehaviorTree/Composites/BTComposite_Selector.rs"]
pub mod bt_composite_selector;
#[path = "../BehaviorTree/Composites/BTComposite_Sequence.rs"]
pub mod bt_composite_sequence;
#[path = "../BehaviorTree/Composites/BTComposite_SimpleParallel.rs"]
pub mod bt_composite_simple_parallel;
#[path = "../BehaviorTree/BTDecorator.rs"]
pub mod bt_decorator;
#[path = "../BehaviorTree/Decorators/BTDecorator_Blackboard.rs"]
pub mod bt_decorator_blackboard;
#[path = "../BehaviorTree/Decorators/BTDecorator_BlackboardBase.rs"]
pub mod bt_decorator_blackboard_base;
#[path = "../BehaviorTree/Decorators/BTDecorator_BlueprintBase.rs"]
pub mod bt_decorator_blueprint_base;
#[path = "../BehaviorTree/Decorators/BTDecorator_CheckGameplayTagsOnActor.rs"]
pub mod bt_decorator_check_gameplay_tags_on_actor;
#[path = "../BehaviorTree/Decorators/BTDecorator_CompareBBEntries.rs"]
pub mod bt_decorator_compare_bb_entries;
#[path = "../BehaviorTree/Decorators/BTDecorator_ConditionalLoop.rs"]
pub mod bt_decorator_conditional_loop;
#[path = "../BehaviorTree/Decorators/BTDecorator_ConeCheck.rs"]
pub mod bt_decorator_cone_check;
#[path = "../BehaviorTree/Decorators/BTDecorator_Cooldown.rs"]
pub mod bt_decorator_cooldown;
#[path = "../BehaviorTree/Decorators/BTDecorator_DoesPathExist.rs"]
pub mod bt_decorator_does_path_exist;
#[path = "../BehaviorTree/Decorators/BTDecorator_ForceSuccess.rs"]
pub mod bt_decorator_force_success;
#[path = "../BehaviorTree/Decorators/BTDecorator_IsAtLocation.rs"]
pub mod bt_decorator_is_at_location;
#[path = "../BehaviorTree/Decorators/BTDecorator_IsBBEntryOfClass.rs"]
pub mod bt_decorator_is_bb_entry_of_class;
#[path = "../BehaviorTree/Decorators/BTDecorator_KeepInCone.rs"]
pub mod bt_decorator_keep_in_cone;
#[path = "../BehaviorTree/Decorators/BTDecorator_Loop.rs"]
pub mod bt_decorator_loop;
#[path = "../BehaviorTree/Decorators/BTDecorator_LoopUntil.rs"]
pub mod bt_decorator_loop_until;
#[path = "../BehaviorTree/Decorators/BTDecorator_ReachedMoveGoal.rs"]
pub mod bt_decorator_reached_move_goal;
#[path = "../BehaviorTree/Decorators/BTDecorator_SetTagCooldown.rs"]
pub mod bt_decorator_set_tag_cooldown;
#[path = "../BehaviorTree/Decorators/BTDecorator_TagCooldown.rs"]
pub mod bt_decorator_tag_cooldown;
#[path = "../BehaviorTree/Decorators/BTDecorator_TimeLimit.rs"]
pub mod bt_decorator_time_limit;
#[path = "../BehaviorTree/BTFunctionLibrary.rs"]
pub mod bt_function_library;
#[path = "../BehaviorTree/BTNode.rs"]
pub mod bt_node;
#[path = "../BehaviorTree/BTService.rs"]
pub mod bt_service;
#[path = "../BehaviorTree/Services/BTService_BlackboardBase.rs"]
pub mod bt_service_blackboard_base;
#[path = "../BehaviorTree/Services/BTService_BlueprintBase.rs"]
pub mod bt_service_blueprint_base;
#[path = "../BehaviorTree/Services/BTService_DefaultFocus.rs"]
pub mod bt_service_default_focus;
#[path = "../BehaviorTree/Services/BTService_RunEQS.rs"]
pub mod bt_service_run_eqs;
#[path = "../BehaviorTree/Tasks/BTTask_BlackboardBase.rs"]
pub mod bt_task_blackboard_base;
#[path = "../BehaviorTree/Tasks/BTTask_BlueprintBase.rs"]
pub mod bt_task_blueprint_base;
#[path = "../BehaviorTree/Tasks/BTTask_FinishWithResult.rs"]
pub mod bt_task_finish_with_result;
#[path = "../BehaviorTree/Tasks/BTTask_GameplayTaskBase.rs"]
pub mod bt_task_gameplay_task_base;
#[path = "../BehaviorTree/Tasks/BTTask_MakeNoise.rs"]
pub mod bt_task_make_noise;
#[path = "../BehaviorTree/Tasks/BTTask_MoveDirectlyToward.rs"]
pub mod bt_task_move_directly_toward;
#[path = "../BehaviorTree/Tasks/BTTask_MoveTo.rs"]
pub mod bt_task_move_to;
#[path = "../BehaviorTree/BTTaskNode.rs"]
pub mod bt_task_node;
#[path = "../BehaviorTree/Tasks/BTTask_PlayAnimation.rs"]
pub mod bt_task_play_animation;
#[path = "../BehaviorTree/Tasks/BTTask_PlaySound.rs"]
pub mod bt_task_play_sound;
#[path = "../BehaviorTree/Tasks/BTTask_RotateToFaceBBEntry.rs"]
pub mod bt_task_rotate_to_face_bb_entry;
#[path = "../BehaviorTree/Tasks/BTTask_RunBehavior.rs"]
pub mod bt_task_run_behavior;
#[path = "../BehaviorTree/Tasks/BTTask_RunBehaviorDynamic.rs"]
pub mod bt_task_run_behavior_dynamic;
#[path = "../BehaviorTree/Tasks/BTTask_RunEQSQuery.rs"]
pub mod bt_task_run_eqs_query;
#[path = "../BehaviorTree/Tasks/BTTask_SetKeyValue.rs"]
pub mod bt_task_set_key_value;
#[path = "../BehaviorTree/Tasks/BTTask_SetTagCooldown.rs"]
pub mod bt_task_set_tag_cooldown;
#[path = "../BehaviorTree/Tasks/BTTask_Wait.rs"]
pub mod bt_task_wait;
#[path = "../BehaviorTree/Tasks/BTTask_WaitBlackboardTime.rs"]
pub mod bt_task_wait_blackboard_time;
#[path = "../DataProviders/AIDataProvider.rs"]
pub mod data_providers_ai_data_provider;
#[path = "../DataProviders/AIDataProvider_QueryParams.rs"]
pub mod data_providers_ai_data_provider_query_params;
#[path = "../DataProviders/AIDataProvider_Random.rs"]
pub mod data_providers_ai_data_provider_random;
#[path = "../DetourCrowdAIController.rs"]
pub mod detour_crowd_ai_controller;
#[path = "../EnvironmentQuery/EnvQuery.rs"]
pub mod env_query;
#[path = "../EnvironmentQuery/EnvQueryContext.rs"]
pub mod env_query_context;
#[path = "../EnvironmentQuery/Contexts/EnvQueryContext_BlueprintBase.rs"]
pub mod env_query_context_blueprint_base;
#[path = "../EnvironmentQuery/Contexts/EnvQueryContext_Item.rs"]
pub mod env_query_context_item;
#[path = "../EnvironmentQuery/Contexts/EnvQueryContext_NavigationData.rs"]
pub mod env_query_context_navigation_data;
#[path = "../EnvironmentQuery/Contexts/EnvQueryContext_Querier.rs"]
pub mod env_query_context_querier;
#[path = "../EnvironmentQuery/EnvQueryDebugHelpers.rs"]
pub mod env_query_debug_helpers;
#[path = "../EnvironmentQuery/EnvQueryGenerator.rs"]
pub mod env_query_generator;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_ActorsOfClass.rs"]
pub mod env_query_generator_actors_of_class;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_BlueprintBase.rs"]
pub mod env_query_generator_blueprint_base;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_Composite.rs"]
pub mod env_query_generator_composite;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_Cone.rs"]
pub mod env_query_generator_cone;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_CurrentLocation.rs"]
pub mod env_query_generator_current_location;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_Donut.rs"]
pub mod env_query_generator_donut;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_OnCircle.rs"]
pub mod env_query_generator_on_circle;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_PathingGrid.rs"]
pub mod env_query_generator_pathing_grid;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_PerceivedActors.rs"]
pub mod env_query_generator_perceived_actors;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_ProjectedPoints.rs"]
pub mod env_query_generator_projected_points;
#[path = "../EnvironmentQuery/Generators/EnvQueryGenerator_SimpleGrid.rs"]
pub mod env_query_generator_simple_grid;
#[path = "../EnvironmentQuery/EnvQueryInstance.rs"]
pub mod env_query_instance;
#[path = "../EnvironmentQuery/EnvQueryInstanceBlueprintWrapper.rs"]
pub mod env_query_instance_blueprint_wrapper;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType.rs"]
pub mod env_query_item_type;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType_Actor.rs"]
pub mod env_query_item_type_actor;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType_ActorBase.rs"]
pub mod env_query_item_type_actor_base;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType_Direction.rs"]
pub mod env_query_item_type_direction;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType_ObjectBase.rs"]
pub mod env_query_item_type_object_base;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType_OrientedPoint.rs"]
pub mod env_query_item_type_oriented_point;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType_Point.rs"]
pub mod env_query_item_type_point;
#[path = "../EnvironmentQuery/Items/EnvQueryItemType_VectorBase.rs"]
pub mod env_query_item_type_vector_base;
#[path = "../EnvironmentQuery/EnvQueryManager.rs"]
pub mod env_query_manager;
#[path = "../EnvironmentQuery/EnvQueryNode.rs"]
pub mod env_query_node;
#[path = "../EnvironmentQuery/EnvQueryOption.rs"]
pub mod env_query_option;
#[path = "../EnvironmentQuery/EnvQueryTest.rs"]
pub mod env_query_test;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Distance.rs"]
pub mod env_query_test_distance;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Dot.rs"]
pub mod env_query_test_dot;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_GameplayTags.rs"]
pub mod env_query_test_gameplay_tags;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Overlap.rs"]
pub mod env_query_test_overlap;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Pathfinding.rs"]
pub mod env_query_test_pathfinding;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_PathfindingBatch.rs"]
pub mod env_query_test_pathfinding_batch;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Project.rs"]
pub mod env_query_test_project;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Random.rs"]
pub mod env_query_test_random;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Trace.rs"]
pub mod env_query_test_trace;
#[path = "../EnvironmentQuery/Tests/EnvQueryTest_Volume.rs"]
pub mod env_query_test_volume;
#[path = "../EnvironmentQuery/EnvQueryTraceHelpers.rs"]
pub mod env_query_trace_helpers;
#[path = "../EnvironmentQuery/EnvQueryTypes.rs"]
pub mod env_query_types;
#[path = "../EnvironmentQuery/EQSRenderingComponent.rs"]
pub mod eqs_rendering_component;
#[path = "../EnvironmentQuery/EQSTestingPawn.rs"]
pub mod eqs_testing_pawn;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_AdaptiveNavigation.rs"]
pub mod gameplay_debugger_adaptive_navigation;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_AI.rs"]
pub mod gameplay_debugger_ai;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_BehaviorTree.rs"]
pub mod gameplay_debugger_behavior_tree;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_EQS.rs"]
pub mod gameplay_debugger_eqs;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_NavLocalGrid.rs"]
pub mod gameplay_debugger_nav_local_grid;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_Navmesh.rs"]
pub mod gameplay_debugger_navmesh;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_Perception.rs"]
pub mod gameplay_debugger_perception;
#[path = "../GameplayDebugger/GameplayDebuggerCategory_PerceptionSystem.rs"]
pub mod gameplay_debugger_perception_system;
#[path = "../GeomUtils.rs"]
pub mod geom_utils;
#[path = "../GridPathAIController.rs"]
pub mod grid_path_ai_controller;
#[path = "../HotSpots/AIHotSpotManager.rs"]
pub mod hot_spots_ai_hot_spot_manager;
#[path = "CrowdFollowingComponent.rs"]
pub mod navigation_crowd_following_component;
#[path = "CrowdManager.rs"]
pub mod navigation_crowd_manager;
#[path = "GeneratedNavLinksProxy.rs"]
pub mod navigation_generated_nav_links_proxy;
#[path = "GridPathFollowingComponent.rs"]
pub mod navigation_grid_path_following_component;
#[path = "MetaNavMeshPath.rs"]
pub mod navigation_meta_nav_mesh_path;
#[path = "NavFilter_AIControllerDefault.rs"]
pub mod navigation_nav_filter_ai_controller_default;
#[path = "NavLinkProxy.rs"]
pub mod navigation_nav_link_proxy;
#[path = "NavLocalGridData.rs"]
pub mod navigation_nav_local_grid_data;
#[path = "NavLocalGridManager.rs"]
pub mod navigation_nav_local_grid_manager;
#[path = "NavigationInterfaces.rs"]
pub mod navigation_navigation_interfaces;
#[path = "PathFollowingManager.rs"]
pub mod navigation_path_following_manager;
#[path = "RecastGraphAStar.rs"]
pub mod navigation_recast_graph_a_star;
#[path = "../Perception/PawnSensingComponent.rs"]
pub mod pawn_sensing_component;
#[path = "../Tasks/AITask.rs"]
pub mod tasks_ai_task;
#[path = "../Tasks/AITask_LockLogic.rs"]
pub mod tasks_ai_task_lock_logic;
#[path = "../Tasks/AITask_MoveTo.rs"]
pub mod tasks_ai_task_move_to;
#[path = "../Tasks/AITask_RunEQS.rs"]
pub mod tasks_ai_task_run_eqs;
#[path = "../BehaviorTree/ValueOrBBKey.rs"]
pub mod value_or_bb_key;
#[path = "../BehaviorTree/ValueOrBBKeyBlueprintUtility.rs"]
pub mod value_or_bb_key_blueprint_utility;
#[path = "../VisualLoggerExtension.rs"]
pub mod visual_logger_extension;
use navigation_system as query;
use ue_core::transform::FVector;
use ue_engine::character_movement::UCharacterMovementComponent;
use ue_engine::pawn::APawn;

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum EPathFollowingResult {
    #[default]
    Idle,
    Moving,
    Success,
    Aborted,
    Blocked,
    Invalid,
}

#[derive(Default)]
pub struct UPathFollowingComponent {
    pub destination: Option<FVector>,
    pub result: EPathFollowingResult,
    corners: Vec<FVector>,
    pending: bool,
    reset_velocity: bool,
    samples: std::collections::VecDeque<FVector>,
    elapsed: f64,
}

impl UPathFollowingComponent {
    /// Abort the active move without interrupting unrelated keyboard input.
    pub fn abort(&mut self) {
        if self.destination.is_some() {
            self.finish(EPathFollowingResult::Aborted)
        }
    }

    /// Drop the active route and clear velocity at the next movement update.
    fn finish(&mut self, result: EPathFollowingResult) {
        self.result = result;
        self.destination = None;
        self.pending = false;
        self.reset_velocity = true;
        self.corners.clear();
    }

    /// Replace the current goal with a world-space point on a traversable surface.
    pub fn request(&mut self, goal: FVector) -> Result<(), String> {
        if !goal.iter().all(|v| v.is_finite()) {
            return Err("Nonfinite goal".into());
        }
        self.destination = Some(goal);
        self.result = EPathFollowingResult::Moving;
        self.pending = true;
        self.corners.clear();
        self.samples.clear();
        self.elapsed = 0.;
        Ok(())
    }

    /// Inspect remaining intermediate points in traversal order.
    pub fn corners(&self) -> impl Iterator<Item = &FVector> {
        self.corners.iter().rev()
    }

    /// Detect blocked moves from the spread of recent navigation locations.
    fn blocked(&mut self, feet: FVector, dt: f64) -> bool {
        self.elapsed += dt;
        if self.elapsed < 0.5 {
            return false;
        }
        self.elapsed %= 0.5;
        if self.samples.len() == 10 {
            self.samples.pop_front();
        }
        self.samples.push_back(feet);
        if self.samples.len() < 10 {
            return false;
        }
        let center: FVector =
            std::array::from_fn(|i| self.samples.iter().map(|p| p[i]).sum::<f64>() / 10.);
        self.samples.iter().all(|p| {
            p.iter()
                .zip(center)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f64>()
                <= 100.
        })
    }

    /// Rebuild the agent route on demand and consume reached corners before steering.
    fn target(
        &mut self,
        world: &ue_engine::UWorld,
        movement: &UCharacterMovementComponent,
        feet: FVector,
        dt: f64,
    ) -> Option<FVector> {
        let goal = self.destination?;
        let reached = |p: FVector, radius: f64| {
            (p[0] - feet[0]).hypot(p[1] - feet[1]) <= radius
                && (p[2] - feet[2]).abs() <= movement.half_height
        };
        if reached(goal, movement.radius) {
            self.finish(EPathFollowingResult::Success);
            return None;
        }
        if self.pending {
            self.pending = false;
            let query = query::FPathFindingQuery {
                world,
                agent: movement,
                goal,
            };
            let Some(route) = query.find_path() else {
                self.finish(EPathFollowingResult::Invalid);
                return None;
            };
            self.corners = route;
        }
        if self.blocked(feet, dt) {
            self.finish(EPathFollowingResult::Blocked);
            return None;
        }
        let step = movement.velocity[0].hypot(movement.velocity[1]) * dt;
        while self
            .corners
            .last()
            .is_some_and(|&p| reached(p, (movement.radius * 0.05).max(step)))
        {
            self.corners.pop();
        }
        Some(self.corners.last().copied().unwrap_or(goal))
    }

    /// Follow the next path segment with character acceleration and final-segment braking.
    pub fn tick(
        &mut self,
        world: &ue_engine::UWorld,
        pawn: &mut APawn,
        movement: &mut UCharacterMovementComponent,
        dt: f64,
    ) {
        if self.destination.is_none() && !self.reset_velocity {
            return;
        }
        let mut feet = movement.position;
        feet[2] -= movement.half_height;
        let goal = self.target(world, movement, feet, dt);
        if std::mem::take(&mut self.reset_velocity) {
            movement.velocity[..2].fill(0.)
        }
        let Some(target) = goal else { return };
        let delta: FVector = std::array::from_fn(|i| target[i] - feet[i]);
        let distance = delta[0].hypot(delta[1]).hypot(delta[2]);
        if distance > f64::EPSILON {
            let braking = movement.braking_deceleration_walking;
            let speed = movement.max_walk_speed;
            let scale = if self.corners.is_empty() && speed > 0. && braking > 0. {
                (distance * 2. * braking / speed.powi(2)).min(1.)
            } else {
                1.
            };
            pawn.add_movement_input(delta.map(|x| x / distance), scale as f32, false);
        }
    }
}
