use crate::ai_perception_types::{FPerceptionListenerID, FPerceptionTargetId, dist_sq_3d};
use std::collections::{HashMap, HashSet};
use ue_core::transform::FVector;

/// Default rebuild interval (seconds) matching UE 6 GSpatialTreeRebuildInterval.
pub const DEFAULT_SPATIAL_TREE_REBUILD_INTERVAL: f32 = 0.2;

/// Default assumed participant max speed (cm/s) matching UE 6 GSpatialTreeEstimatedMaxSpeed.
pub const DEFAULT_SPATIAL_TREE_ESTIMATED_MAX_SPEED: f32 = 450.0;

/// Spatial transition kind emitted during emitter-detector sweeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ESpatialTransitionKind {
    Enter = 0,
    Exit = 1,
}

/// Detector entry registered in the spatial perception registry.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FSpatialDetectorRow {
    pub listener_id: FPerceptionListenerID,
    pub owner_id: u64,
    pub location: FVector,
    pub enter_radius: f32,
    pub exit_radius: f32,
}

/// Emitter entry registered in the spatial perception registry.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FSpatialEmitterRow {
    pub target_id: FPerceptionTargetId,
    pub owner_id: u64,
    pub location: FVector,
    pub radius: f32,
}

/// Spatial enter/exit transition event emitted by the registry sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FSpatialTransition {
    pub listener_id: FPerceptionListenerID,
    pub target_id: FPerceptionTargetId,
    pub kind: ESpatialTransitionKind,
}

/// Spatial emitter/detector sweep registry matching UE 6 UAIPerceptionSpatialRegistry.
#[derive(Debug, Clone, PartialEq)]
pub struct UAIPerceptionSpatialRegistry {
    pub rebuild_interval: f32,
    pub estimated_max_speed: f32,
    pub tree_age: f32,
    pub detectors: HashMap<FPerceptionListenerID, FSpatialDetectorRow>,
    pub emitters: HashMap<FPerceptionTargetId, FSpatialEmitterRow>,
    pub active_pairs: HashSet<(FPerceptionListenerID, FPerceptionTargetId)>,
}

impl Default for UAIPerceptionSpatialRegistry {
    /// Initialize spatial registry with UE 6 default rebuild interval and speed inflation.
    fn default() -> Self {
        Self {
            rebuild_interval: DEFAULT_SPATIAL_TREE_REBUILD_INTERVAL,
            estimated_max_speed: DEFAULT_SPATIAL_TREE_ESTIMATED_MAX_SPEED,
            tree_age: 0.0,
            detectors: HashMap::new(),
            emitters: HashMap::new(),
            active_pairs: HashSet::new(),
        }
    }
}

impl UAIPerceptionSpatialRegistry {
    /// Register or update a spatial detector row.
    pub fn upsert_detector(&mut self, row: FSpatialDetectorRow) {
        self.detectors.insert(row.listener_id, row);
    }

    /// Register or update a spatial emitter row.
    pub fn upsert_emitter(&mut self, row: FSpatialEmitterRow) {
        self.emitters.insert(row.target_id, row);
    }

    /// Query all detector listeners whose inflated sphere overlaps `(point, radius)`.
    pub fn query_detectors(&self, point: FVector, radius: f32) -> Vec<FPerceptionListenerID> {
        let inflation = self.estimated_max_speed * self.tree_age;
        let mut hits = Vec::new();
        for row in self.detectors.values() {
            let dist_sq = dist_sq_3d(row.location, point);
            let total_r = row.enter_radius + radius + inflation;
            if dist_sq <= total_r * total_r {
                hits.push(row.listener_id);
            }
        }
        hits
    }

    /// Sweep all emitter-detector pairs with enter/exit hysteresis and emit transitions.
    pub fn sweep(&mut self, delta_seconds: f32) -> Vec<FSpatialTransition> {
        self.tree_age += delta_seconds;
        if self.tree_age >= self.rebuild_interval {
            self.tree_age = 0.0;
        }
        let mut transitions = Vec::new();
        for detector in self.detectors.values() {
            for emitter in self.emitters.values() {
                if detector.owner_id != 0 && detector.owner_id == emitter.owner_id {
                    continue;
                }
                let pair = (detector.listener_id, emitter.target_id);
                let dist_sq = dist_sq_3d(detector.location, emitter.location);
                let was_active = self.active_pairs.contains(&pair);
                if !was_active {
                    let enter_r = detector.enter_radius + emitter.radius;
                    if dist_sq <= enter_r * enter_r {
                        self.active_pairs.insert(pair);
                        transitions.push(FSpatialTransition {
                            listener_id: detector.listener_id,
                            target_id: emitter.target_id,
                            kind: ESpatialTransitionKind::Enter,
                        });
                    }
                } else {
                    let exit_r = detector.exit_radius.max(detector.enter_radius) + emitter.radius;
                    if dist_sq > exit_r * exit_r {
                        self.active_pairs.remove(&pair);
                        transitions.push(FSpatialTransition {
                            listener_id: detector.listener_id,
                            target_id: emitter.target_id,
                            kind: ESpatialTransitionKind::Exit,
                        });
                    }
                }
            }
        }
        transitions
    }
}
