use crate::movie_scene_component_registry::FComponentRegistry;
use crate::movie_scene_entity_ids::FComponentTypeID;

/// Canonical Sequencer ECS component IDs matching UE 6 FBuiltInComponentTypes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FBuiltInComponentTypes {
    pub eval_time: FComponentTypeID,
    pub instance_handle: FComponentTypeID,
    pub bound_object: FComponentTypeID,
    pub float_result: FComponentTypeID,
    pub double_result: FComponentTypeID,
    pub bool_result: FComponentTypeID,
    pub integer_result: FComponentTypeID,
    pub weight_and_easing_result: FComponentTypeID,
    pub tag_needs_link: FComponentTypeID,
    pub tag_needs_unlink: FComponentTypeID,
    pub tag_restore_state: FComponentTypeID,
}

impl FBuiltInComponentTypes {
    /// Register all built-in Sequencer ECS component types into `registry`.
    pub fn register_all(registry: &mut FComponentRegistry) -> Self {
        Self {
            eval_time: registry.register_component("EvalTime", 8, false),
            instance_handle: registry.register_component("InstanceHandle", 4, false),
            bound_object: registry.register_component("BoundObject", 8, false),
            float_result: registry.register_component("FloatResult", 4, false),
            double_result: registry.register_component("DoubleResult", 8, false),
            bool_result: registry.register_component("BoolResult", 1, false),
            integer_result: registry.register_component("IntegerResult", 4, false),
            weight_and_easing_result: registry.register_component(
                "WeightAndEasingResult",
                8,
                false,
            ),
            tag_needs_link: registry.register_component("NeedsLink", 0, true),
            tag_needs_unlink: registry.register_component("NeedsUnlink", 0, true),
            tag_restore_state: registry.register_component("RestoreState", 0, true),
        }
    }
}
