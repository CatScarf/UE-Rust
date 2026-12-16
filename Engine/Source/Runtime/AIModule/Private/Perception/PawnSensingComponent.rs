use crate::ai_perception_types::dist_sq_3d;
use ue_core::transform::FVector;

/// Legacy pawn sight and hearing component matching UE 6 UPawnSensingComponent.
#[derive(Debug, Clone, PartialEq)]
pub struct UPawnSensingComponent {
    pub hearing_threshold: f32,
    pub los_hearing_threshold: f32,
    pub sight_radius: f32,
    pub sensing_interval: f32,
    pub hearing_max_sound_age: f32,
    pub enable_sensing_updates: bool,
    pub only_sense_players: bool,
    pub see_pawns: bool,
    pub hear_noises: bool,
    pub peripheral_vision_angle: f32,
    pub peripheral_vision_cosine: f32,
}

impl Default for UPawnSensingComponent {
    /// Initialize pawn sensing defaults matching UE 6 constructor values.
    fn default() -> Self {
        let angle = 90.0_f32;
        Self {
            hearing_threshold: 1400.0,
            los_hearing_threshold: 2800.0,
            sight_radius: 5000.0,
            sensing_interval: 0.5,
            hearing_max_sound_age: 1.0,
            enable_sensing_updates: true,
            only_sense_players: true,
            see_pawns: true,
            hear_noises: true,
            peripheral_vision_angle: angle,
            peripheral_vision_cosine: angle.to_radians().cos(),
        }
    }
}

impl UPawnSensingComponent {
    /// Update peripheral vision half-angle in degrees and recompute cached cosine.
    pub fn set_peripheral_vision_angle(&mut self, new_angle_deg: f32) {
        self.peripheral_vision_angle = new_angle_deg;
        self.peripheral_vision_cosine = new_angle_deg.to_radians().cos();
    }

    /// Evaluate whether `target_loc` lies inside the sight radius and vision cone.
    pub fn could_see_pawn(
        &self,
        sensor_loc: FVector,
        sensor_dir: FVector,
        target_loc: FVector,
    ) -> bool {
        if !self.see_pawns {
            return false;
        }
        let dist_sq = dist_sq_3d(sensor_loc, target_loc);
        if dist_sq > self.sight_radius * self.sight_radius {
            return false;
        }
        if dist_sq <= 1e-6 {
            return true;
        }
        let inv_len = 1.0 / (dist_sq as f64).sqrt();
        let dir = [
            (target_loc[0] - sensor_loc[0]) * inv_len,
            (target_loc[1] - sensor_loc[1]) * inv_len,
            (target_loc[2] - sensor_loc[2]) * inv_len,
        ];
        let dot = (dir[0] * sensor_dir[0] + dir[1] * sensor_dir[1] + dir[2] * sensor_dir[2]) as f32;
        dot >= self.peripheral_vision_cosine
    }

    /// Evaluate whether a noise at `noise_loc` is audible based on `has_los` threshold.
    pub fn can_hear(&self, sensor_loc: FVector, noise_loc: FVector, has_los: bool) -> bool {
        if !self.hear_noises {
            return false;
        }
        let dist_sq = dist_sq_3d(sensor_loc, noise_loc);
        let limit = if has_los {
            self.los_hearing_threshold
        } else {
            self.hearing_threshold
        };
        dist_sq <= limit * limit
    }
}
