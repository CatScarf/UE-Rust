//! Full Sequencer ECS evaluation linker, multi-track blending, and pre-animated state restoration matching UE 6 `UMovieSceneEntitySystemLinker`.

use std::collections::BTreeMap;

use crate::FMovieSceneFloatChannel;
use crate::built_in_component_types::FBuiltInComponentTypes;
use crate::movie_scene_blender_system::UMovieSceneBlenderSystem;
use crate::movie_scene_blender_system_types::FMovieSceneBlendChannelID;
use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_component_registry::FComponentRegistry;
use crate::movie_scene_entity_ids::{FComponentMask, FMovieSceneEntityID};
use crate::movie_scene_entity_manager::FEntityManager;
use crate::movie_scene_entity_system_graphs::FMovieSceneEntitySystemGraph;
use crate::movie_scene_pre_animated_capture_source::FPreAnimatedStateMetaData;
use crate::movie_scene_pre_animated_state_extension::FMovieScenePreAnimatedStateExtension;
use crate::movie_scene_restore_state_params::FRestoreStateParams;
use crate::movie_scene_section::EMovieSceneBlendType;
use crate::movie_scene_sequence_transform::FMovieSceneSequenceTransform;

const SMALL_NUMBER: f64 = 1e-10;

/// Smooth cubic ease-in / ease-out envelope matching UE 6 `FMovieSceneBuiltInEasingFunction::CubicInOut`.
pub fn evaluate_ease_envelope(
    local_frame: f64,
    range_start: f64,
    range_end: f64,
    ease_in_frames: f64,
    ease_out_frames: f64,
) -> f64 {
    if local_frame < range_start || local_frame > range_end {
        return 0.0;
    }
    let mut w = 1.0;
    if ease_in_frames > SMALL_NUMBER {
        let u = ((local_frame - range_start) / ease_in_frames).clamp(0.0, 1.0);
        w *= u * u * (3.0 - 2.0 * u);
    }
    if ease_out_frames > SMALL_NUMBER {
        let u = ((range_end - local_frame) / ease_out_frames).clamp(0.0, 1.0);
        w *= u * u * (3.0 - 2.0 * u);
    }
    w
}

/// Authored track entity descriptor bound into `UMovieSceneEntitySystemLinker`.
#[derive(Debug, Clone)]
pub struct FMovieSceneTrackEntitySpec {
    pub source_key: u64,
    pub object_id: u64,
    pub property_id: u32,
    pub blend_type: EMovieSceneBlendType,
    pub weight: f64,
    pub range_start: f64,
    pub range_end: f64,
    pub ease_in_frames: f64,
    pub ease_out_frames: f64,
    pub wants_restore_state: bool,
    pub time_transform: FMovieSceneSequenceTransform,
    pub channel: FMovieSceneFloatChannel,
}

/// 9-channel evaluated 3D transform result `(translation, rotation_euler_deg, scale)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FMovieSceneEvaluatedTransform {
    pub translation: [f64; 3],
    pub rotation: [f64; 3],
    pub scale: [f64; 3],
}

impl Default for FMovieSceneEvaluatedTransform {
    /// Construct an identity 9-channel evaluated transform.
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

/// Bound entity record linking an ECS entity ID with its track specification and blend channel.
#[derive(Debug, Clone)]
struct FLinkedTrackEntity {
    entity_id: FMovieSceneEntityID,
    spec: FMovieSceneTrackEntitySpec,
    blend_channel: Option<FMovieSceneBlendChannelID>,
}

/// Central Sequencer ECS linker owning EntityManager, SystemGraph, Blender, and PreAnimatedState matching UE 6 `UMovieSceneEntitySystemLinker`.
#[derive(Debug, Default, Clone)]
pub struct UMovieSceneEntitySystemLinker {
    pub component_registry: FComponentRegistry,
    pub built_in_components: FBuiltInComponentTypes,
    pub entity_manager: FEntityManager,
    pub system_graph: FMovieSceneEntitySystemGraph,
    pub pre_animated_state: FMovieScenePreAnimatedStateExtension,
    pub blender: UMovieSceneBlenderSystem,
    linked_entities: Vec<FLinkedTrackEntity>,
    target_channels: BTreeMap<(u64, u32), FMovieSceneBlendChannelID>,
    pre_anim_entry_map: BTreeMap<(u64, u32), u32>,
    next_pre_anim_entry: u32,
}

impl PartialEq for UMovieSceneEntitySystemLinker {
    /// Compare core ECS registries and state extensions.
    fn eq(&self, other: &Self) -> bool {
        self.component_registry == other.component_registry
            && self.built_in_components == other.built_in_components
            && self.entity_manager == other.entity_manager
            && self.system_graph == other.system_graph
            && self.pre_animated_state == other.pre_animated_state
            && self.blender == other.blender
    }
}

impl UMovieSceneEntitySystemLinker {
    /// Create a linker with all built-in Sequencer component types pre-registered.
    pub fn new() -> Self {
        let mut component_registry = FComponentRegistry::default();
        let built_in_components = FBuiltInComponentTypes::register_all(&mut component_registry);
        Self {
            component_registry,
            built_in_components,
            entity_manager: FEntityManager::default(),
            system_graph: FMovieSceneEntitySystemGraph::default(),
            pre_animated_state: FMovieScenePreAnimatedStateExtension::default(),
            blender: UMovieSceneBlenderSystem::default(),
            linked_entities: Vec::new(),
            target_channels: BTreeMap::new(),
            pre_anim_entry_map: BTreeMap::new(),
            next_pre_anim_entry: 1,
        }
    }

    /// Capture a property's pre-animated baseline value before sequence evaluation mutates it.
    pub fn capture_pre_animated_value(
        &mut self,
        source_key: u64,
        object_id: u64,
        property_id: u32,
        initial_value: f64,
        wants_restore_state: bool,
    ) -> u32 {
        let key = (object_id, property_id);
        let entry_index = *self.pre_anim_entry_map.entry(key).or_insert_with(|| {
            let idx = self.next_pre_anim_entry;
            self.next_pre_anim_entry = self.next_pre_anim_entry.saturating_add(1);
            idx
        });
        self.pre_animated_state
            .storage
            .save_value(entry_index, initial_value);
        self.pre_animated_state.capture_sources.begin_tracking(
            source_key,
            FPreAnimatedStateMetaData {
                root_instance_handle: source_key as u32,
                entry_index,
                wants_restore_state,
            },
        );
        entry_index
    }

    /// Spawn a Sequencer ECS entity for one animated property track and queue it for linking.
    pub fn spawn_track_entity(&mut self, spec: FMovieSceneTrackEntitySpec) -> FMovieSceneEntityID {
        let mut mask = FComponentMask::default();
        mask.set(self.built_in_components.eval_time);
        mask.set(self.built_in_components.bound_object);
        mask.set(self.built_in_components.float_result);
        mask.set(self.built_in_components.weight_and_easing_result);
        mask.set(self.built_in_components.tag_needs_link);
        if spec.wants_restore_state {
            mask.set(self.built_in_components.tag_restore_state);
        }
        let entity_id = self.entity_manager.allocate_entity(mask);
        if let Some(rec) = self.entity_manager.entities.get_mut(&entity_id) {
            rec.object_components
                .insert(self.built_in_components.bound_object, spec.object_id);
        }
        self.linked_entities.push(FLinkedTrackEntity {
            entity_id,
            spec,
            blend_channel: None,
        });
        entity_id
    }

    /// Return the number of currently linked track entities managed by this linker.
    pub fn num_linked_entities(&self) -> usize {
        self.linked_entities.len()
    }

    /// Run Instantiation -> TimeWarp + Channel Evaluation -> Multi-Track Blending for `root_frame`.
    pub fn evaluate_frame(
        &mut self,
        root_frame: f64,
        initial_values: &BTreeMap<(u64, u32), f64>,
    ) -> Result<BTreeMap<(u64, u32), f64>, String> {
        if !root_frame.is_finite() {
            return Err(format!("Invalid Sequencer root_frame {root_frame}"));
        }

        // Phase 1: Instantiation / Linking — allocate blend channels and clear NeedsLink tags.
        for item in &mut self.linked_entities {
            let target = (item.spec.object_id, item.spec.property_id);
            if item.blend_channel.is_none() {
                let channel = *self
                    .target_channels
                    .entry(target)
                    .or_insert_with(|| self.blender.allocate_blend_channel());
                item.blend_channel = Some(channel);
            }
            if let Some(rec) = self.entity_manager.entities.get_mut(&item.entity_id) {
                let bit = self.built_in_components.tag_needs_link.0;
                if bit < 128 {
                    rec.mask.0 &= !(1u128 << bit);
                }
            }
        }

        // Reset blend accumulators for this evaluation tick.
        for state in &mut self.blender.blend_states {
            *state = Default::default();
        }

        // Phase 2: Evaluation — apply sequence time-warp, channel interpolation, and easing weight.
        let root_time = FFrameTime::from_decimal(root_frame);
        let mut active_targets: BTreeMap<(u64, u32), FMovieSceneBlendChannelID> = BTreeMap::new();

        for item in &self.linked_entities {
            let local_frame = item
                .spec
                .time_transform
                .transform_time(root_time)
                .as_decimal();
            let ease = evaluate_ease_envelope(
                local_frame,
                item.spec.range_start,
                item.spec.range_end,
                item.spec.ease_in_frames,
                item.spec.ease_out_frames,
            );
            let effective_weight = (item.spec.weight * ease).max(0.0);
            if effective_weight <= SMALL_NUMBER {
                continue;
            }
            let Some(sampled) = item.spec.channel.evaluate(local_frame)? else {
                continue;
            };
            self.entity_manager.set_scalar(
                item.entity_id,
                self.built_in_components.eval_time,
                local_frame,
            );
            self.entity_manager.set_scalar(
                item.entity_id,
                self.built_in_components.float_result,
                sampled,
            );
            self.entity_manager.set_scalar(
                item.entity_id,
                self.built_in_components.weight_and_easing_result,
                effective_weight,
            );

            if let Some(ch) = item.blend_channel {
                let state = &mut self.blender.blend_states[ch.channel_id as usize];
                match item.spec.blend_type {
                    EMovieSceneBlendType::Absolute => {
                        state.add_absolute(sampled, effective_weight);
                    }
                    EMovieSceneBlendType::Additive => {
                        state.add_additive(sampled, effective_weight);
                    }
                    EMovieSceneBlendType::Relative => {
                        state.add_relative(sampled, effective_weight);
                    }
                    EMovieSceneBlendType::AdditiveFromBase => {
                        state.additive_from_base_total += sampled * effective_weight;
                    }
                }
                active_targets.insert((item.spec.object_id, item.spec.property_id), ch);
            }
        }

        // Phase 3: Resolution — resolve blended values against pre-animated / initial baselines.
        let mut results = BTreeMap::new();
        for (target, ch) in active_targets {
            let baseline = initial_values
                .get(&target)
                .copied()
                .or_else(|| {
                    self.pre_anim_entry_map
                        .get(&target)
                        .and_then(|idx| self.pre_animated_state.storage.saved_values.get(idx))
                        .copied()
                })
                .unwrap_or(0.0);
            let resolved = self.blender.blend_states[ch.channel_id as usize].resolve(baseline);
            results.insert(target, resolved);
        }
        Ok(results)
    }

    /// Evaluate 9 transform property channels (`base_property_id..base_property_id+9`) for `object_id`.
    pub fn evaluate_transform(
        &mut self,
        root_frame: f64,
        object_id: u64,
        base_property_id: u32,
        initial: FMovieSceneEvaluatedTransform,
    ) -> Result<FMovieSceneEvaluatedTransform, String> {
        let mut init_map = BTreeMap::new();
        let initial_vals = [
            initial.translation[0],
            initial.translation[1],
            initial.translation[2],
            initial.rotation[0],
            initial.rotation[1],
            initial.rotation[2],
            initial.scale[0],
            initial.scale[1],
            initial.scale[2],
        ];
        for (offset, &val) in initial_vals.iter().enumerate() {
            init_map.insert((object_id, base_property_id + offset as u32), val);
        }
        let evaluated = self.evaluate_frame(root_frame, &init_map)?;
        let get = |offset: u32, fallback: f64| {
            evaluated
                .get(&(object_id, base_property_id + offset))
                .copied()
                .unwrap_or(fallback)
        };
        Ok(FMovieSceneEvaluatedTransform {
            translation: [
                get(0, initial.translation[0]),
                get(1, initial.translation[1]),
                get(2, initial.translation[2]),
            ],
            rotation: [
                get(3, initial.rotation[0]),
                get(4, initial.rotation[1]),
                get(5, initial.rotation[2]),
            ],
            scale: [
                get(6, initial.scale[0]),
                get(7, initial.scale[1]),
                get(8, initial.scale[2]),
            ],
        })
    }

    /// Unlink all entities owned by `source_key`, release unused blend channels, and restore pre-animated state.
    pub fn unlink_source_and_restore(&mut self, source_key: u64) -> Vec<((u64, u32), f64)> {
        let mut removed_targets = Vec::new();
        let mut kept = Vec::with_capacity(self.linked_entities.len());
        for item in self.linked_entities.drain(..) {
            if item.spec.source_key == source_key {
                self.entity_manager.free_entity(item.entity_id);
                removed_targets.push((item.spec.object_id, item.spec.property_id));
            } else {
                kept.push(item);
            }
        }
        self.linked_entities = kept;

        for target in removed_targets {
            let still_used = self
                .linked_entities
                .iter()
                .any(|e| (e.spec.object_id, e.spec.property_id) == target);
            if !still_used && let Some(ch) = self.target_channels.remove(&target) {
                self.blender.release_blend_channel(ch);
            }
        }

        let restored_raw = self
            .pre_animated_state
            .restore_source(source_key, FRestoreStateParams::default());
        let mut reverse_map: BTreeMap<u32, (u64, u32)> = BTreeMap::new();
        for (&target, &entry_idx) in &self.pre_anim_entry_map {
            reverse_map.insert(entry_idx, target);
        }
        let mut restored = Vec::new();
        for (entry_idx, val) in restored_raw {
            if let Some(&target) = reverse_map.get(&entry_idx) {
                restored.push((target, val));
            }
        }
        restored
    }
}
