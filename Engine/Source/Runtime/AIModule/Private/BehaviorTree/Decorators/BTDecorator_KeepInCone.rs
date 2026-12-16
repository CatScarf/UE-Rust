use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::bt_decorator::UBTDecorator;
use ue_core::transform::FVector;

/// Continuous cone containment decorator matching UE 6 UBTDecorator_KeepInCone.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_KeepInCone {
    pub base: UBTDecorator,
    pub cone_half_angle_deg: f32,
    pub cone_origin: FBlackboardKeySelector,
    pub observed: FBlackboardKeySelector,
    pub initial_direction: FVector,
}

impl Default for UBTDecorator_KeepInCone {
    /// Initialize keep-in-cone decorator with 45-degree half-angle.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            cone_half_angle_deg: 45.0,
            cone_origin: FBlackboardKeySelector::default(),
            observed: FBlackboardKeySelector::default(),
            initial_direction: [1.0, 0.0, 0.0],
        }
    }
}

impl UBTDecorator_KeepInCone {
    /// Record initial cone axis when execution enters the decorated branch.
    pub fn on_execution_start(&mut self, origin: FVector, observed_loc: FVector) {
        let d = [
            observed_loc[0] - origin[0],
            observed_loc[1] - origin[1],
            observed_loc[2] - origin[2],
        ];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len > 1e-6 {
            self.initial_direction = [d[0] / len, d[1] / len, d[2] / len];
        }
    }

    /// Return true while `observed_loc` remains within the recorded cone from `origin`.
    pub fn is_within_cone(&self, origin: FVector, observed_loc: FVector) -> bool {
        let d = [
            observed_loc[0] - origin[0],
            observed_loc[1] - origin[1],
            observed_loc[2] - origin[2],
        ];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let raw = if len <= 1e-6 {
            true
        } else {
            let dot = ((d[0] * self.initial_direction[0]
                + d[1] * self.initial_direction[1]
                + d[2] * self.initial_direction[2])
                / len) as f32;
            dot >= self.cone_half_angle_deg.to_radians().cos()
        };
        self.base.apply_inversion(raw)
    }
}
