use crate::ai_perception_types;
use crate::ai_sense::UAISense;
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Sight query visibility status matching UE 6 EVisibilityResult.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EVisibilityResult {
    #[default]
    NotVisible = 0,
    Visible = 1,
    Pending = 2,
}

/// Per-listener sight configuration digest matching UE 6 FDigestedSightProperties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FDigestedSightProperties {
    pub peripheral_vision_angle_cos: f32,
    pub lose_peripheral_vision_angle_cos: f32,
    pub sight_radius_sq: f32,
    pub lose_sight_radius_sq: f32,
    pub auto_success_range_sq: f32,
    pub point_of_view_backward_offset: f32,
    pub near_clipping_radius_sq: f32,
    pub affiliation_flags: ai_perception_types::FAISenseAffiliationFilter,
}

impl Default for FDigestedSightProperties {
    /// Initialize default UE 6 sight radius (3000), lose radius (3500), and 90-degree half-angle.
    fn default() -> Self {
        Self::from_config(
            3000.0,
            3500.0,
            90.0,
            -1.0,
            -1.0,
            0.0,
            0.0,
            ai_perception_types::FAISenseAffiliationFilter::default(),
        )
    }
}

impl FDigestedSightProperties {
    /// Digest raw UE 6 UAISenseConfig_Sight parameters into squared radii and cosine thresholds.
    #[allow(clippy::too_many_arguments)]
    pub fn from_config(
        sight_radius: f32,
        lose_sight_radius: f32,
        peripheral_angle_deg: f32,
        lose_peripheral_angle_deg: f32,
        auto_success_range: f32,
        pov_backward_offset: f32,
        near_clipping_radius: f32,
        affiliation_flags: ai_perception_types::FAISenseAffiliationFilter,
    ) -> Self {
        let lose_deg = if lose_peripheral_angle_deg < 0.0 {
            peripheral_angle_deg
        } else {
            lose_peripheral_angle_deg
        };
        let clamp_cos = |deg: f32| deg.clamp(0.0, 180.0).to_radians().cos();
        Self {
            peripheral_vision_angle_cos: clamp_cos(peripheral_angle_deg),
            lose_peripheral_vision_angle_cos: clamp_cos(lose_deg),
            sight_radius_sq: sight_radius * sight_radius,
            lose_sight_radius_sq: lose_sight_radius * lose_sight_radius,
            auto_success_range_sq: if auto_success_range > 0.0 {
                auto_success_range * auto_success_range
            } else {
                -1.0
            },
            point_of_view_backward_offset: pov_backward_offset,
            near_clipping_radius_sq: near_clipping_radius * near_clipping_radius,
            affiliation_flags,
        }
    }
}

/// Pairwise sight evaluation query matching UE 6 FAISightQuery.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FAISightQuery {
    pub observer_id: ai_perception_types::FPerceptionListenerID,
    pub target_id: ai_perception_types::FPerceptionTargetId,
    pub score: f32,
    pub importance: f32,
    pub last_seen_location: FVector,
    pub was_visible: bool,
}

/// Sight sense implementation matching UE 6 UAISense_Sight.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense_Sight {
    pub base: UAISense,
    pub max_traces_per_tick: usize,
    pub max_async_traces_per_tick: usize,
    pub min_queries_per_time_slice_check: usize,
    pub max_time_slice_per_tick: f64,
    pub high_importance_query_distance_threshold_sq: f32,
    pub max_query_importance: f32,
    pub sight_limit_query_importance: f32,
    pub digested_properties:
        HashMap<ai_perception_types::FPerceptionListenerID, FDigestedSightProperties>,
    pub registered_targets:
        HashMap<ai_perception_types::FPerceptionTargetId, ai_perception_types::FPerceptionTarget>,
    pub queries_list: Vec<FAISightQuery>,
}

impl Default for UAISense_Sight {
    /// Initialize sight sense with UE 6 default budgets and auto-register pawns flag.
    fn default() -> Self {
        Self {
            base: UAISense {
                sense_id: ai_perception_types::FAISenseID::SIGHT,
                auto_register_all_pawns_as_sources: true,
                wants_new_pawn_notification: true,
                ..UAISense::default()
            },
            max_traces_per_tick: 6,
            max_async_traces_per_tick: 10,
            min_queries_per_time_slice_check: 40,
            max_time_slice_per_tick: 0.005,
            high_importance_query_distance_threshold_sq: 300.0 * 300.0,
            max_query_importance: 60.0,
            sight_limit_query_importance: 10.0,
            digested_properties: HashMap::new(),
            registered_targets: HashMap::new(),
            queries_list: Vec::new(),
        }
    }
}

impl UAISense_Sight {
    /// Register or update sight properties for `listener_id`.
    pub fn register_listener(
        &mut self,
        listener_id: ai_perception_types::FPerceptionListenerID,
        props: FDigestedSightProperties,
    ) {
        self.digested_properties.insert(listener_id, props);
        self.base.request_immediate_update();
    }

    /// Register a sight target and seed queries for all active listeners.
    pub fn register_target(&mut self, target: ai_perception_types::FPerceptionTarget) {
        if !target.is_valid() {
            return;
        }
        let target_id = target.id;
        self.registered_targets.insert(target_id, target);
        for &observer_id in self.digested_properties.keys() {
            if !self
                .queries_list
                .iter()
                .any(|q| q.observer_id == observer_id && q.target_id == target_id)
            {
                self.queries_list.push(FAISightQuery {
                    observer_id,
                    target_id,
                    ..FAISightQuery::default()
                });
            }
        }
        self.base.request_immediate_update();
    }

    /// Evaluate UE 6 sight distance, near-clipping, auto-success, and vision cone hysteresis.
    pub fn should_automatically_see_or_check_cone(
        listener: &ai_perception_types::FPerceptionListener,
        target: &ai_perception_types::FPerceptionTarget,
        props: &FDigestedSightProperties,
        was_visible: bool,
    ) -> (bool, bool) {
        if listener.owner_actor_id == target.actor_id {
            return (false, false);
        }
        if !props
            .affiliation_flags
            .should_sense_team(listener.team_id, target.team_id)
        {
            return (false, false);
        }
        let dist_sq = ai_perception_types::dist_sq_3d(listener.cached_location, target.location);
        if dist_sq < props.near_clipping_radius_sq {
            return (false, false);
        }
        let max_dist_sq = if was_visible {
            props.lose_sight_radius_sq
        } else {
            props.sight_radius_sq
        };
        if dist_sq > max_dist_sq {
            return (false, false);
        }
        if was_visible
            && props.auto_success_range_sq > 0.0
            && dist_sq <= props.auto_success_range_sq
        {
            return (true, true);
        }
        let off = props.point_of_view_backward_offset as f64;
        let shifted = [
            listener.cached_location[0] - listener.cached_direction[0] * off,
            listener.cached_location[1] - listener.cached_direction[1] * off,
            listener.cached_location[2] - listener.cached_direction[2] * off,
        ];
        let cv = [
            target.location[0] - shifted[0],
            target.location[1] - shifted[1],
            target.location[2] - shifted[2],
        ];
        let len_sq = cv[0] * cv[0] + cv[1] * cv[1] + cv[2] * cv[2];
        if len_sq <= 1e-8 {
            return (true, false);
        }
        let inv_len = 1.0 / len_sq.sqrt();
        let dir = [cv[0] * inv_len, cv[1] * inv_len, cv[2] * inv_len];
        let d = listener.cached_direction;
        let fwd_len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let fwd = if fwd_len > 1e-6 {
            [d[0] / fwd_len, d[1] / fwd_len, d[2] / fwd_len]
        } else {
            [1.0, 0.0, 0.0]
        };
        let cos_angle = (dir[0] * fwd[0] + dir[1] * fwd[1] + dir[2] * fwd[2]) as f32;
        let threshold = if was_visible {
            props.lose_peripheral_vision_angle_cos
        } else {
            props.peripheral_vision_angle_cos
        };
        (cos_angle >= threshold, false)
    }

    /// Evaluate sight queries against a caller-provided line-of-sight predicate and emit stimuli.
    pub fn update<F>(
        &mut self,
        listeners: &HashMap<
            ai_perception_types::FPerceptionListenerID,
            ai_perception_types::FPerceptionListener,
        >,
        mut line_of_sight: F,
    ) -> Vec<(
        ai_perception_types::FPerceptionListenerID,
        ai_perception_types::FPerceptionTarget,
        ai_perception_types::FAIStimulus,
    )>
    where
        F: FnMut(FVector, FVector) -> bool,
    {
        let mut out = Vec::new();
        let mut traces_used = 0usize;
        for query in &mut self.queries_list {
            let (Some(listener), Some(props), Some(target)) = (
                listeners.get(&query.observer_id),
                self.digested_properties.get(&query.observer_id),
                self.registered_targets.get(&query.target_id),
            ) else {
                continue;
            };
            let (in_cone, auto_seen) = Self::should_automatically_see_or_check_cone(
                listener,
                target,
                props,
                query.was_visible,
            );
            let is_visible = if auto_seen {
                true
            } else if in_cone && traces_used < self.max_traces_per_tick {
                traces_used += 1;
                line_of_sight(listener.cached_location, target.location)
            } else {
                false
            };
            if is_visible != query.was_visible || is_visible {
                query.was_visible = is_visible;
                if is_visible {
                    query.last_seen_location = target.location;
                }
                let stim = ai_perception_types::FAIStimulus::new(
                    ai_perception_types::FAISenseID::SIGHT,
                    if is_visible { 1.0 } else { 0.0 },
                    target.location,
                    listener.cached_location,
                    is_visible,
                    f32::MAX,
                );
                out.push((query.observer_id, *target, stim));
            }
        }
        out
    }
}
