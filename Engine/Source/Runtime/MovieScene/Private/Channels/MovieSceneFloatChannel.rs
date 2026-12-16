#[path = "../EntitySystem/BuiltInComponentTypes.rs"]
pub mod built_in_component_types;
#[path = "../EditorSequenceNavigationDefs.rs"]
pub mod editor_sequence_navigation_defs;
#[path = "../EntitySystem/EntityAllocationIterator.rs"]
pub mod entity_allocation_iterator;
#[path = "../Evaluation/EventContextsPlaybackCapability.rs"]
pub mod event_contexts_playback_capability;
#[path = "../Evaluation/EventTriggerControlPlaybackCapability.rs"]
pub mod event_trigger_control_playback_capability;
#[path = "../EventHandlers/IFolderEventHandler.rs"]
pub mod i_folder_event_handler;
#[path = "../Evaluation/IMovieSceneCustomClockSource.rs"]
pub mod i_movie_scene_custom_clock_source;
#[path = "../EntitySystem/IMovieSceneEntityProvider.rs"]
pub mod i_movie_scene_entity_provider;
#[path = "../Evaluation/IMovieSceneEvaluationHook.rs"]
pub mod i_movie_scene_evaluation_hook;
#[path = "../Evaluation/IMovieScenePlaybackCapability.rs"]
pub mod i_movie_scene_playback_capability;
#[path = "../IMovieSceneRetimingInterface.rs"]
pub mod i_movie_scene_retiming_interface;
#[path = "../EntitySystem/IMovieSceneTaskScheduler.rs"]
pub mod i_movie_scene_task_scheduler;
#[path = "../Compilation/IMovieSceneTrackTemplateProducer.rs"]
pub mod i_movie_scene_track_template_producer;
#[path = "../INodeAndChannelMappings.rs"]
pub mod i_node_and_channel_mappings;
#[path = "../EventHandlers/ISectionEventHandler.rs"]
pub mod i_section_event_handler;
#[path = "../EventHandlers/ISequenceDataEventHandler.rs"]
pub mod i_sequence_data_event_handler;
#[path = "../EventHandlers/ISignedObjectEventHandler.rs"]
pub mod i_signed_object_event_handler;
#[path = "../MovieScene.rs"]
pub mod movie_scene;
#[path = "../Evaluation/Blending/MovieSceneAccumulatedBlendState.rs"]
pub mod movie_scene_accumulated_blend_state;
#[path = "../Evaluation/MovieSceneAnimTypeID.rs"]
pub mod movie_scene_anim_type_id;
#[path = "MovieSceneAudioTriggerChannel.rs"]
pub mod movie_scene_audio_trigger_channel;
#[path = "../MovieSceneBinding.rs"]
pub mod movie_scene_binding;
#[path = "../MovieSceneBindingEventReceiverInterface.rs"]
pub mod movie_scene_binding_event_receiver_interface;
#[path = "../Sections/MovieSceneBindingLifetimeSection.rs"]
pub mod movie_scene_binding_lifetime_section;
#[path = "../EntitySystem/MovieSceneBindingLifetimeSystem.rs"]
pub mod movie_scene_binding_lifetime_system;
#[path = "../Tracks/MovieSceneBindingLifetimeTrack.rs"]
pub mod movie_scene_binding_lifetime_track;
#[path = "../MovieSceneBindingOverrides.rs"]
pub mod movie_scene_binding_overrides;
#[path = "../MovieSceneBindingProxy.rs"]
pub mod movie_scene_binding_proxy;
#[path = "../MovieSceneBindingReferences.rs"]
pub mod movie_scene_binding_references;
#[path = "../Evaluation/Blending/MovieSceneBlendType.rs"]
pub mod movie_scene_blend_type;
#[path = "../EntitySystem/MovieSceneBlenderSystem.rs"]
pub mod movie_scene_blender_system;
#[path = "../EntitySystem/MovieSceneBlenderSystemTypes.rs"]
pub mod movie_scene_blender_system_types;
#[path = "../Evaluation/Blending/MovieSceneBlendingAccumulator.rs"]
pub mod movie_scene_blending_accumulator;
#[path = "MovieSceneBoolChannel.rs"]
pub mod movie_scene_bool_channel;
#[path = "../Sections/MovieSceneBoolSection.rs"]
pub mod movie_scene_bool_section;
#[path = "../EntitySystem/MovieSceneBoundObjectInstantiator.rs"]
pub mod movie_scene_bound_object_instantiator;
#[path = "../EntitySystem/MovieSceneBoundSceneComponentInstantiator.rs"]
pub mod movie_scene_bound_scene_component_instantiator;
#[path = "MovieSceneByteChannel.rs"]
pub mod movie_scene_byte_channel;
#[path = "../EntitySystem/MovieSceneCachedEntityFilterResult.rs"]
pub mod movie_scene_cached_entity_filter_result;
#[path = "MovieSceneChannel.rs"]
pub mod movie_scene_channel;
#[path = "MovieSceneChannelData.rs"]
pub mod movie_scene_channel_data;
#[path = "../MovieSceneChannelEditingHelpers.rs"]
pub mod movie_scene_channel_editing_helpers;
#[path = "MovieSceneChannelEditorData.rs"]
pub mod movie_scene_channel_editor_data;
#[path = "MovieSceneChannelHandle.rs"]
pub mod movie_scene_channel_handle;
#[path = "MovieSceneChannelOverrideContainer.rs"]
pub mod movie_scene_channel_override_container;
#[path = "MovieSceneChannelProxy.rs"]
pub mod movie_scene_channel_proxy;
#[path = "../MovieSceneClipboard.rs"]
pub mod movie_scene_clipboard;
#[path = "../MovieSceneClock.rs"]
pub mod movie_scene_clock;
#[path = "../MovieSceneCommonHelpers.rs"]
pub mod movie_scene_common_helpers;
#[path = "../Compilation/MovieSceneCompiledDataManager.rs"]
pub mod movie_scene_compiled_data_manager;
#[path = "../Compilation/MovieSceneCompiledVolatilityManager.rs"]
pub mod movie_scene_compiled_volatility_manager;
#[path = "../Compilation/MovieSceneCompilerRules.rs"]
pub mod movie_scene_compiler_rules;
#[path = "../EntitySystem/MovieSceneComponentAccessors.rs"]
pub mod movie_scene_component_accessors;
#[path = "../EntitySystem/MovieSceneComponentRegistry.rs"]
pub mod movie_scene_component_registry;
#[path = "../Conditions/MovieSceneCondition.rs"]
pub mod movie_scene_condition;
#[path = "MovieSceneCurveChannelCommon.rs"]
pub mod movie_scene_curve_channel_common;
#[path = "MovieSceneCurveChannelImpl.rs"]
pub mod movie_scene_curve_channel_impl;
#[path = "../Bindings/MovieSceneCustomBinding.rs"]
pub mod movie_scene_custom_binding;
#[path = "../EntitySystem/MovieSceneDecompositionQuery.rs"]
pub mod movie_scene_decomposition_query;
#[path = "../Decorations/MovieSceneDecorationContainer.rs"]
pub mod movie_scene_decoration_container;
#[path = "../MovieSceneDynamicBinding.rs"]
pub mod movie_scene_dynamic_binding;
#[path = "../MovieSceneDynamicBindingInvoker.rs"]
pub mod movie_scene_dynamic_binding_invoker;
#[path = "../Generators/MovieSceneEasingCurves.rs"]
pub mod movie_scene_easing_curves;
#[path = "../EntitySystem/MovieSceneEntityFactory.rs"]
pub mod movie_scene_entity_factory;
#[path = "../EntitySystem/MovieSceneEntityGroupingSystem.rs"]
pub mod movie_scene_entity_grouping_system;
#[path = "../EntitySystem/MovieSceneEntityIDs.rs"]
pub mod movie_scene_entity_ids;
#[path = "../EntitySystem/MovieSceneEntityInstantiatorSystem.rs"]
pub mod movie_scene_entity_instantiator_system;
#[path = "../EntitySystem/MovieSceneEntityLedger.rs"]
pub mod movie_scene_entity_ledger;
#[path = "../EntitySystem/MovieSceneEntityManager.rs"]
pub mod movie_scene_entity_manager;
#[path = "../EntitySystem/MovieSceneEntityMutations.rs"]
pub mod movie_scene_entity_mutations;
#[path = "../EntitySystem/MovieSceneEntitySystem.rs"]
pub mod movie_scene_entity_system;
#[path = "../EntitySystem/MovieSceneEntitySystemDirectedGraph.rs"]
pub mod movie_scene_entity_system_directed_graph;
#[path = "../EntitySystem/MovieSceneEntitySystemGraphs.rs"]
pub mod movie_scene_entity_system_graphs;
#[path = "../EntitySystem/MovieSceneEntitySystemLinker.rs"]
pub mod movie_scene_entity_system_linker;
#[path = "../EntitySystem/MovieSceneEntitySystemRunner.rs"]
pub mod movie_scene_entity_system_runner;
#[path = "../EntitySystem/MovieSceneEntitySystemTypes.rs"]
pub mod movie_scene_entity_system_types;
#[path = "../Evaluation/MovieSceneEvalTemplate.rs"]
pub mod movie_scene_eval_template;
#[path = "../EntitySystem/MovieSceneEvalTimeSystem.rs"]
pub mod movie_scene_eval_time_system;
#[path = "../Evaluation/MovieSceneEvaluationCustomVersion.rs"]
pub mod movie_scene_evaluation_custom_version;
#[path = "../Evaluation/MovieSceneEvaluationField.rs"]
pub mod movie_scene_evaluation_field;
#[path = "../EntitySystem/MovieSceneEvaluationHookSystem.rs"]
pub mod movie_scene_evaluation_hook_system;
#[path = "../Evaluation/MovieSceneEvaluationState.rs"]
pub mod movie_scene_evaluation_state;
#[path = "../Evaluation/MovieSceneEvaluationTemplate.rs"]
pub mod movie_scene_evaluation_template;
#[path = "../Evaluation/MovieSceneEvaluationTemplateInstance.rs"]
pub mod movie_scene_evaluation_template_instance;
#[path = "../Evaluation/MovieSceneEvaluationTrack.rs"]
pub mod movie_scene_evaluation_track;
#[path = "../Evaluation/MovieSceneEvaluationTree.rs"]
pub mod movie_scene_evaluation_tree;
#[path = "../Compilation/MovieSceneEvaluationTreePopulationRules.rs"]
pub mod movie_scene_evaluation_tree_population_rules;
#[path = "../Evaluation/MovieSceneExecutionTokens.rs"]
pub mod movie_scene_execution_tokens;
#[path = "../MovieSceneFolder.rs"]
pub mod movie_scene_folder;
#[path = "../MovieSceneFrameMigration.rs"]
pub mod movie_scene_frame_migration;
#[path = "../Conditions/MovieSceneGroupCondition.rs"]
pub mod movie_scene_group_condition;
#[path = "../Sections/MovieSceneHookSection.rs"]
pub mod movie_scene_hook_section;
#[path = "../EntitySystem/MovieSceneInitialValueCache.rs"]
pub mod movie_scene_initial_value_cache;
#[path = "../Evaluation/Blending/MovieSceneInitialValueStore.rs"]
pub mod movie_scene_initial_value_store;
#[path = "../EntitySystem/MovieSceneInitialValueSystem.rs"]
pub mod movie_scene_initial_value_system;
#[path = "../EntitySystem/MovieSceneInstanceRegistry.rs"]
pub mod movie_scene_instance_registry;
#[path = "MovieSceneIntegerChannel.rs"]
pub mod movie_scene_integer_channel;
#[path = "MovieSceneInterpolation.rs"]
pub mod movie_scene_interpolation;
#[path = "../EntitySystem/MovieSceneInterrogation.rs"]
pub mod movie_scene_interrogation;
#[path = "../MovieSceneKeyStructHelper.rs"]
pub mod movie_scene_key_struct_helper;
#[path = "../Decorations/MovieSceneLanguagePreviewDecoration.rs"]
pub mod movie_scene_language_preview_decoration;
#[path = "../MovieSceneLegacyPlayer.rs"]
pub mod movie_scene_legacy_player;
#[path = "../MovieSceneMarkedFrame.rs"]
pub mod movie_scene_marked_frame;
#[path = "../MovieSceneMetaData.rs"]
pub mod movie_scene_meta_data;
#[path = "../MovieSceneModule.rs"]
pub mod movie_scene_module;
#[path = "../Evaluation/Blending/MovieSceneMultiChannelBlending.rs"]
pub mod movie_scene_multi_channel_blending;
#[path = "../Decorations/MovieSceneMuteSoloDecoration.rs"]
pub mod movie_scene_mute_solo_decoration;
#[path = "../MovieSceneMutualComponentInclusivity.rs"]
pub mod movie_scene_mutual_component_inclusivity;
#[path = "../MovieSceneNameableTrack.rs"]
pub mod movie_scene_nameable_track;
#[path = "../Variants/MovieSceneNumericVariant.rs"]
pub mod movie_scene_numeric_variant;
#[path = "../MovieSceneObjectBindingID.rs"]
pub mod movie_scene_object_binding_id;
#[path = "MovieSceneObjectPathChannel.rs"]
pub mod movie_scene_object_path_channel;
#[path = "MovieScenePiecewiseCurve.rs"]
pub mod movie_scene_piecewise_curve;
#[path = "../Variants/MovieScenePlayRateCurve.rs"]
pub mod movie_scene_play_rate_curve;
#[path = "../Evaluation/MovieScenePlayback.rs"]
pub mod movie_scene_playback;
#[path = "../Evaluation/MovieScenePlaybackCapabilities.rs"]
pub mod movie_scene_playback_capabilities;
#[path = "../Evaluation/MovieScenePlaybackManager.rs"]
pub mod movie_scene_playback_manager;
#[path = "../MovieScenePlayer.rs"]
pub mod movie_scene_player;
#[path = "../MovieScenePossessable.rs"]
pub mod movie_scene_possessable;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedCaptureSource.rs"]
pub mod movie_scene_pre_animated_capture_source;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedCaptureSources.rs"]
pub mod movie_scene_pre_animated_capture_sources;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedObjectGroupManager.rs"]
pub mod movie_scene_pre_animated_object_group_manager;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedObjectStorage.rs"]
pub mod movie_scene_pre_animated_object_storage;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedObjectTokenStorage.rs"]
pub mod movie_scene_pre_animated_object_token_storage;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedRootTokenStorage.rs"]
pub mod movie_scene_pre_animated_root_token_storage;
#[path = "../Evaluation/MovieScenePreAnimatedState.rs"]
pub mod movie_scene_pre_animated_state;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedStateExtension.rs"]
pub mod movie_scene_pre_animated_state_extension;
#[path = "../Evaluation/PreAnimatedState/MovieScenePreAnimatedStateStorage.rs"]
pub mod movie_scene_pre_animated_state_storage;
#[path = "../EntitySystem/MovieScenePreAnimatedStateSystem.rs"]
pub mod movie_scene_pre_animated_state_system;
#[path = "../MovieScenePropertyBinding.rs"]
pub mod movie_scene_property_binding;
#[path = "../EntitySystem/MovieScenePropertyComponentHandler.rs"]
pub mod movie_scene_property_component_handler;
#[path = "../EntitySystem/MovieScenePropertyRegistry.rs"]
pub mod movie_scene_property_registry;
#[path = "../EntitySystem/MovieScenePropertySystemTypes.rs"]
pub mod movie_scene_property_system_types;
#[path = "../Evaluation/MovieScenePropertyTemplate.rs"]
pub mod movie_scene_property_template;
#[path = "../Bindings/MovieSceneReplaceableBinding.rs"]
pub mod movie_scene_replaceable_binding;
#[path = "../Evaluation/PreAnimatedState/MovieSceneRestoreStateParams.rs"]
pub mod movie_scene_restore_state_params;
#[path = "../EntitySystem/MovieSceneRootInstantiatorSystem.rs"]
pub mod movie_scene_root_instantiator_system;
#[path = "../Evaluation/MovieSceneRootOverridePath.rs"]
pub mod movie_scene_root_override_path;
#[path = "../Decorations/MovieSceneScalingAnchors.rs"]
pub mod movie_scene_scaling_anchors;
#[path = "../MovieSceneSection.rs"]
pub mod movie_scene_section;
#[path = "../Decorations/MovieSceneSectionAnchorsDecoration.rs"]
pub mod movie_scene_section_anchors_decoration;
#[path = "MovieSceneSectionChannelOverrideRegistry.rs"]
pub mod movie_scene_section_channel_override_registry;
#[path = "../Sections/MovieSceneSectionTimingParameters.rs"]
pub mod movie_scene_section_timing_parameters;
#[path = "../Compilation/MovieSceneSegmentCompiler.rs"]
pub mod movie_scene_segment_compiler;
#[path = "../MovieSceneSequence.rs"]
pub mod movie_scene_sequence;
#[path = "../Evaluation/MovieSceneSequenceHierarchy.rs"]
pub mod movie_scene_sequence_hierarchy;
#[path = "../EntitySystem/MovieSceneSequenceInstance.rs"]
pub mod movie_scene_sequence_instance;
#[path = "../MovieSceneSequenceInstanceData.rs"]
pub mod movie_scene_sequence_instance_data;
#[path = "../MovieSceneSequencePlayer.rs"]
pub mod movie_scene_sequence_player;
#[path = "../MovieSceneSequenceTickInterval.rs"]
pub mod movie_scene_sequence_tick_interval;
#[path = "../MovieSceneSequenceTickManager.rs"]
pub mod movie_scene_sequence_tick_manager;
#[path = "../Evaluation/MovieSceneSequenceTransform.rs"]
pub mod movie_scene_sequence_transform;
#[path = "../EntitySystem/MovieSceneSequenceUpdaters.rs"]
pub mod movie_scene_sequence_updaters;
#[path = "../MovieSceneSequenceVisitor.rs"]
pub mod movie_scene_sequence_visitor;
#[path = "../Evaluation/MovieSceneSequenceWeights.rs"]
pub mod movie_scene_sequence_weights;
#[path = "../EntitySystem/MovieSceneSharedPlaybackState.rs"]
pub mod movie_scene_shared_playback_state;
#[path = "../MetaData/MovieSceneShotMetaData.rs"]
pub mod movie_scene_shot_meta_data;
#[path = "../MovieSceneSignedObject.rs"]
pub mod movie_scene_signed_object;
#[path = "../MovieSceneSpawnRegister.rs"]
pub mod movie_scene_spawn_register;
#[path = "../Sections/MovieSceneSpawnSection.rs"]
pub mod movie_scene_spawn_section;
#[path = "../Tracks/MovieSceneSpawnTrack.rs"]
pub mod movie_scene_spawn_track;
#[path = "../MovieSceneSpawnable.rs"]
pub mod movie_scene_spawnable;
#[path = "../MovieSceneSpawnableAnnotation.rs"]
pub mod movie_scene_spawnable_annotation;
#[path = "../Bindings/MovieSceneSpawnableBinding.rs"]
pub mod movie_scene_spawnable_binding;
#[path = "../EntitySystem/MovieSceneSpawnablesSystem.rs"]
pub mod movie_scene_spawnables_system;
#[path = "../Sections/MovieSceneSubSection.rs"]
pub mod movie_scene_sub_section;
#[path = "../Tracks/MovieSceneSubTrack.rs"]
pub mod movie_scene_sub_track;
#[path = "../EntitySystem/MovieSceneSystemTaskDependencies.rs"]
pub mod movie_scene_system_task_dependencies;
#[path = "../EntitySystem/MovieSceneTaskScheduler.rs"]
pub mod movie_scene_task_scheduler;
#[path = "../MovieSceneTemplateInterrogation.rs"]
pub mod movie_scene_template_interrogation;
#[path = "../Evaluation/MovieSceneTimeArray.rs"]
pub mod movie_scene_time_array;
#[path = "../MovieSceneTimeController.rs"]
pub mod movie_scene_time_controller;
#[path = "../MovieSceneTimeHelpers.rs"]
pub mod movie_scene_time_helpers;
#[path = "MovieSceneTimeWarpChannel.rs"]
pub mod movie_scene_time_warp_channel;
#[path = "../Variants/MovieSceneTimeWarpCurve.rs"]
pub mod movie_scene_time_warp_curve;
#[path = "../Decorations/MovieSceneTimeWarpDecoration.rs"]
pub mod movie_scene_time_warp_decoration;
#[path = "../Variants/MovieSceneTimeWarpGetter.rs"]
pub mod movie_scene_time_warp_getter;
#[path = "../Sections/MovieSceneTimeWarpSection.rs"]
pub mod movie_scene_time_warp_section;
#[path = "../Tracks/MovieSceneTimeWarpTrack.rs"]
pub mod movie_scene_time_warp_track;
#[path = "../Variants/MovieSceneTimeWarpVariant.rs"]
pub mod movie_scene_time_warp_variant;
#[path = "../Variants/MovieSceneTimeWarpVariantPayloads.rs"]
pub mod movie_scene_time_warp_variant_payloads;
#[path = "../Evaluation/MovieSceneTimeWarping.rs"]
pub mod movie_scene_time_warping;
#[path = "../MovieSceneTrack.rs"]
pub mod movie_scene_track;
#[path = "../MovieSceneTrackEvaluationField.rs"]
pub mod movie_scene_track_evaluation_field;
#[path = "../Evaluation/Instances/MovieSceneTrackEvaluator.rs"]
pub mod movie_scene_track_evaluator;
#[path = "../Evaluation/MovieSceneTrackImplementation.rs"]
pub mod movie_scene_track_implementation;
#[path = "../EntitySystem/TrackInstance/MovieSceneTrackInstance.rs"]
pub mod movie_scene_track_instance;
#[path = "../EntitySystem/TrackInstance/MovieSceneTrackInstanceSystem.rs"]
pub mod movie_scene_track_instance_system;
#[path = "../Decorations/MovieSceneTrackRowDecoration.rs"]
pub mod movie_scene_track_row_decoration;
#[path = "../Evaluation/PersistentEvaluationData.rs"]
pub mod persistent_evaluation_data;
#[path = "../Evaluation/SequenceDirectorPlaybackCapability.rs"]
pub mod sequence_director_playback_capability;
#[path = "../TrackInstancePropertyBindings.rs"]
pub mod track_instance_property_bindings;
use ue_core::archive::FArchive;
#[path = "MovieSceneDoubleChannel.rs"]
mod double;
pub use double::FMovieSceneDoubleChannel;

/// Programmatic keyframe specification for constructing `FMovieSceneFloatChannel` curves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMovieSceneFloatKeySpec {
    pub frame: i32,
    pub value: f64,
    pub arrive_tangent: f32,
    pub leave_tangent: f32,
    pub arrive_weight: f32,
    pub leave_weight: f32,
    pub interpolation: u8,
    pub weight_mode: u8,
}

impl FMovieSceneFloatKeySpec {
    /// Construct a linear keyframe (`interpolation = 0`).
    pub fn linear(frame: i32, value: f64) -> Self {
        Self {
            frame,
            value,
            arrive_tangent: 0.0,
            leave_tangent: 0.0,
            arrive_weight: 0.0,
            leave_weight: 0.0,
            interpolation: 0,
            weight_mode: 0,
        }
    }

    /// Construct a constant-hold keyframe (`interpolation = 1`).
    pub fn constant(frame: i32, value: f64) -> Self {
        Self {
            interpolation: 1,
            ..Self::linear(frame, value)
        }
    }

    /// Construct an unweighted cubic Hermite keyframe (`interpolation = 2`).
    pub fn cubic(frame: i32, value: f64, arrive_tangent: f32, leave_tangent: f32) -> Self {
        Self {
            frame,
            value,
            arrive_tangent,
            leave_tangent,
            arrive_weight: 0.0,
            leave_weight: 0.0,
            interpolation: 2,
            weight_mode: 0,
        }
    }

    /// Construct a weighted cubic Bezier keyframe (`weight_mode`: 1=arrive, 2=leave, 3=both).
    pub fn weighted_cubic(
        frame: i32,
        value: f64,
        arrive_tangent: f32,
        leave_tangent: f32,
        arrive_weight: f32,
        leave_weight: f32,
        weight_mode: u8,
    ) -> Self {
        Self {
            frame,
            value,
            arrive_tangent,
            leave_tangent,
            arrive_weight,
            leave_weight,
            interpolation: 2,
            weight_mode,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct FMovieSceneFloatValue {
    value: f64,
    arrive: f32,
    leave: f32,
    arrive_weight: f32,
    leave_weight: f32,
    interpolation: u8,
    weight: u8,
}

impl FMovieSceneFloatValue {
    /// Decode the little-endian value, tangents, and tangent weights without casting archive memory.
    fn read(ar: &mut FArchive<'_>, wide: bool) -> Result<Self, String> {
        let value = component(ar, "value", wide).map_err(|e| format!("Key value: {e}"))?;
        let arrive = number(ar, "arrive tangent").map_err(|e| format!("Key tangent: {e}"))?;
        let leave = number(ar, "leave tangent").map_err(|e| format!("Key tangent: {e}"))?;
        let flags = ar
            .take(16)
            .map_err(|e| format!("Key weights and modes: {e}"))?;
        let arrive_weight = f32::from_le_bytes([flags[0], flags[1], flags[2], flags[3]]);
        let leave_weight = f32::from_le_bytes([flags[4], flags[5], flags[6], flags[7]]);
        Ok(Self {
            value,
            arrive,
            leave,
            arrive_weight: if arrive_weight.is_finite() {
                arrive_weight
            } else {
                0.0
            },
            leave_weight: if leave_weight.is_finite() {
                leave_weight
            } else {
                0.0
            },
            weight: flags[8],
            interpolation: flags[12],
        })
    }

    /// Evaluate linear, constant, unweighted cubic Hermite, or weighted cubic Bezier interpolation.
    fn between(self, next: Self, span: f64, t: f64) -> Result<f64, String> {
        let a = self.value;
        let b = next.value;
        match self.interpolation {
            0 => Ok(a + (b - a) * t),
            1 => Ok(a),
            2 if self.weight & 2 == 0 && next.weight & 1 == 0 => {
                let u = 1. - t;
                let slope0 = span * f64::from(self.leave);
                let slope1 = span * f64::from(next.arrive);
                Ok(a * u * u * (1. + 2. * t)
                    + b * t * t * (1. + 2. * u)
                    + t * u * (u * slope0 - t * slope1))
            }
            2 => Ok(eval_weighted_cubic_bezier(self, next, span, t)),
            kind => Err(format!("Invalid curve interpolation {kind}")),
        }
    }
}

/// Evaluate 2D weighted cubic Bezier curve `(X(u), Y(u))` matching UE 6 `WeightedEvalForTwoKeys`.
fn eval_weighted_cubic_bezier(
    k0: FMovieSceneFloatValue,
    k1: FMovieSceneFloatValue,
    span: f64,
    t_norm: f64,
) -> f64 {
    let one_third = span / 3.0;
    let leave_slope = f64::from(k0.leave);
    let arrive_slope = f64::from(k1.arrive);

    let (dx0, dy0) = if (k0.weight & 2) != 0 {
        let inv_hypot = 1.0 / (1.0 + leave_slope * leave_slope).sqrt();
        let dx = (f64::from(k0.leave_weight) * inv_hypot).clamp(0.0, span);
        (dx, dx * leave_slope)
    } else {
        (one_third, one_third * leave_slope)
    };
    let (dx1, dy1) = if (k1.weight & 1) != 0 {
        let inv_hypot = 1.0 / (1.0 + arrive_slope * arrive_slope).sqrt();
        let dx = (f64::from(k1.arrive_weight) * inv_hypot).clamp(0.0, span);
        (dx, dx * arrive_slope)
    } else {
        (one_third, one_third * arrive_slope)
    };

    let x1 = dx0;
    let x2 = span - dx1;
    let target_x = (t_norm * span).clamp(0.0, span);

    // Solve monotone cubic Bezier X(u) = target_x via guarded Newton-Raphson + bisection.
    let eval_x = |u: f64| {
        let mu = 1.0 - u;
        3.0 * mu * mu * u * x1 + 3.0 * mu * u * u * x2 + u * u * u * span
    };
    let eval_dx = |u: f64| {
        let mu = 1.0 - u;
        3.0 * mu * mu * x1 + 6.0 * mu * u * (x2 - x1) + 3.0 * u * u * (span - x2)
    };
    let mut lo = 0.0;
    let mut hi = 1.0;
    let mut u = t_norm.clamp(0.0, 1.0);
    for _ in 0..24 {
        let err = eval_x(u) - target_x;
        if err.abs() <= 1e-12 {
            break;
        }
        if err < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        let deriv = eval_dx(u);
        let candidate = if deriv.abs() > 1e-12 {
            u - err / deriv
        } else {
            0.5 * (lo + hi)
        };
        u = if candidate > lo && candidate < hi {
            candidate
        } else {
            0.5 * (lo + hi)
        };
    }

    let y0 = k0.value;
    let y1 = y0 + dy0;
    let y3 = k1.value;
    let y2 = y3 - dy1;
    let mu = 1.0 - u;
    mu * mu * mu * y0 + 3.0 * mu * mu * u * y1 + 3.0 * mu * u * u * y2 + u * u * u * y3
}

/// Decode finite float values with the original bit pattern.
fn number(ar: &mut FArchive<'_>, label: &str) -> Result<f32, String> {
    let value = f32::from_bits(ar.i32(label).map_err(|e| format!("Read {label}: {e}"))? as u32);
    if !value.is_finite() {
        return Err(format!("Nonfinite {label}"));
    }
    Ok(value)
}

/// Read double channel ordinates without widening the serialized float tangents.
fn component(ar: &mut FArchive<'_>, label: &str, wide: bool) -> Result<f64, String> {
    if wide {
        ar.doubles::<1>()
            .map(|v| v[0])
            .map_err(|e| format!("Channel {label}: {e}"))
    } else {
        number(ar, label)
            .map(f64::from)
            .map_err(|e| format!("Float {label}: {e}"))
    }
}

#[derive(Clone, Debug)]
pub struct FMovieSceneFloatChannel {
    times: Vec<i32>,
    values: Vec<FMovieSceneFloatValue>,
    default: Option<f64>,
    extrapolation: [u8; 2],
    pub tick_resolution: [i32; 2],
}

impl FMovieSceneFloatChannel {
    /// Construct a validated float channel programmatically from sorted key specifications.
    pub fn from_keys(
        keys: Vec<FMovieSceneFloatKeySpec>,
        extrapolation: [u8; 2],
    ) -> Result<Self, String> {
        let mut times = Vec::with_capacity(keys.len());
        let mut values = Vec::with_capacity(keys.len());
        for key in keys {
            if !key.value.is_finite()
                || !key.arrive_tangent.is_finite()
                || !key.leave_tangent.is_finite()
            {
                return Err(format!("Non-finite keyframe at frame {}", key.frame));
            }
            if times.last().is_some_and(|&last| key.frame <= last) {
                return Err(format!(
                    "Keys must be strictly increasing at frame {}",
                    key.frame
                ));
            }
            times.push(key.frame);
            values.push(FMovieSceneFloatValue {
                value: key.value,
                arrive: key.arrive_tangent,
                leave: key.leave_tangent,
                arrive_weight: key.arrive_weight,
                leave_weight: key.leave_weight,
                interpolation: key.interpolation,
                weight: key.weight_mode,
            });
        }
        Ok(Self {
            times,
            values,
            default: None,
            extrapolation,
            tick_resolution: [24_000, 1],
        })
    }

    /// Decode the versioned native float channel representation used by editor sequences.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        Self::decode(bytes, false).map_err(|e| format!("Float channel: {e}"))
    }

    /// Share time, tangent and extrapolation decoding across both numeric channel types.
    fn decode(bytes: &[u8], wide: bool) -> Result<Self, String> {
        let mut ar = FArchive::new(bytes);
        let modes = ar
            .take(2)
            .map_err(|e| format!("Channel boundary modes: {e}"))?;
        let extrapolation = [modes[0], modes[1]];
        let width = ar
            .count("frame stride")
            .map_err(|e| format!("Frame layout: {e}"))?;
        let count = ar
            .count("key times")
            .map_err(|e| format!("Frame count: {e}"))?;
        if width != 4 || count > bytes.len() / 32 {
            return Err(format!("Invalid frame layout {count} x {width}"));
        }
        let mut times = Vec::with_capacity(count);
        for i in 0..count {
            let time = ar
                .i32("key time")
                .map_err(|e| format!("Key {i} time: {e}"))?;
            if times.last().is_some_and(|&last| time <= last) {
                return Err(format!("Unordered key at frame {time}"));
            }
            times.push(time)
        }
        let stride = ar
            .count("value stride")
            .map_err(|e| format!("Value layout: {e}"))?;
        let n = ar
            .count("key values")
            .map_err(|e| format!("Value count: {e}"))?;
        if stride != if wide { 32 } else { 28 } || n != count {
            return Err(format!("Invalid value layout {n} x {stride}"));
        }
        let mut values = Vec::with_capacity(count);
        for i in 0..count {
            values.push(
                FMovieSceneFloatValue::read(&mut ar, wide)
                    .map_err(|e| format!("Key {i} value: {e}"))?,
            );
        }
        let default = if wide {
            let v = component(&mut ar, "default", true).map_err(|e| format!("Default: {e}"))?;
            ar.boolean()
                .map_err(|e| format!("Has default: {e}"))?
                .then_some(v)
        } else {
            let v = number(&mut ar, "default").map_err(|e| format!("Default: {e}"))?;
            ar.boolean()
                .map_err(|e| format!("Has default: {e}"))?
                .then_some(f64::from(v))
        };
        let numerator = ar
            .i32("tick resolution numerator")
            .map_err(|e| format!("Tick resolution numerator: {e}"))?;
        let denominator = ar
            .i32("tick resolution denominator")
            .map_err(|e| format!("Tick resolution denominator: {e}"))?;
        if ar.position != bytes.len() {
            ar.boolean().map_err(|e| format!("Curve visibility: {e}"))?;
        }
        if ar.position != bytes.len() || denominator <= 0 {
            return Err(format!("Invalid channel trailer at {}", ar.position));
        }
        Ok(Self {
            times,
            values,
            default,
            extrapolation,
            tick_resolution: [numerator, denominator],
        })
    }

    /// Sample a channel in its authored frame units, including constant and repeating tails.
    pub fn evaluate(&self, frame: f64) -> Result<Option<f64>, String> {
        if !frame.is_finite() {
            return Err("Invalid channel time".into());
        }
        if self.times.is_empty() {
            return Ok(self.default);
        }
        let last = self.times.len() - 1;
        if last == 0 {
            return Ok(Some(self.values[0].value));
        }
        let first_time = f64::from(self.times[0]);
        let last_time = f64::from(self.times[last]);
        let mut sample = frame;
        let mut offset = 0.;
        if frame < first_time || frame > last_time {
            let post = frame > last_time;
            let edge = if post { last } else { 0 };
            let value = self.values[edge].value;
            let mode = self.extrapolation[usize::from(post)];
            match mode {
                4 => return Ok(Some(value)),
                5 => return Ok(None),
                3 => {
                    let i = if post { last - 1 } else { 0 };
                    let slope = match self.values[edge].interpolation {
                        1 => 0.,
                        2 if post => f64::from(self.values[edge].leave),
                        2 => f64::from(self.values[edge].arrive),
                        _ => {
                            (self.values[i + 1].value - self.values[i].value)
                                / (f64::from(self.times[i + 1]) - f64::from(self.times[i]))
                        }
                    };
                    return Ok(Some(value + (frame - f64::from(self.times[edge])) * slope));
                }
                0..=2 => {
                    let period = last_time - first_time;
                    let cycles = if post {
                        ((frame - last_time) / period).ceil()
                    } else {
                        ((frame - first_time) / period).floor()
                    };
                    sample = (frame - cycles * period).clamp(first_time, last_time);
                    if mode == 1 {
                        offset = cycles * (self.values[last].value - self.values[0].value)
                    }
                    if mode == 2 && cycles.rem_euclid(2.) == 1. {
                        sample = first_time + (last_time - sample)
                    }
                }
                _ => return Err(format!("Invalid extrapolation {mode}")),
            }
        }
        let i = self
            .times
            .partition_point(|&t| f64::from(t) <= sample)
            .saturating_sub(1);
        let start = f64::from(self.times[i]);
        if i == last || sample == start {
            return Ok(Some(self.values[i].value + offset));
        }
        let span = f64::from(self.times[i + 1]) - start;
        let value = self.values[i]
            .between(self.values[i + 1], span, (sample - start) / span)
            .map_err(|e| format!("Sample frame {sample}: {e}"))?;
        Ok(Some(value + offset))
    }
}
