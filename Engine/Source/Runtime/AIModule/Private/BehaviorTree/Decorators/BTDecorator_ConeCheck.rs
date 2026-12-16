use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::bt_decorator::UBTDecorator;
use ue_core::transform::FVector;

/// Directional cone angle check decorator matching UE 6 UBTDecorator_ConeCheck.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_ConeCheck {
    pub base: UBTDecorator,
    pub cone_half_angle_deg: f32,
    pub cone_origin: FBlackboardKeySelector,
    pub cone_direction: FBlackboardKeySelector,
    pub observed: FBlackboardKeySelector,
}

impl Default for UBTDecorator_ConeCheck {
    /// Initialize cone check with UE 6 default 45-degree half-angle.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            cone_half_angle_deg: 45.0,
            cone_origin: FBlackboardKeySelector::default(),
            cone_direction: FBlackboardKeySelector::default(),
            observed: FBlackboardKeySelector::default(),
        }
    }
}

impl UBTDecorator_ConeCheck {
    /// Evaluate whether `observed_loc` lies inside the cone from `origin` along `direction`.
    pub fn check_cone(&self, origin: FVector, direction: FVector, observed_loc: FVector) -> bool {
        let to_obs = [
            observed_loc[0] - origin[0],
            observed_loc[1] - origin[1],
            observed_loc[2] - origin[2],
        ];
        let la = (direction[0] * direction[0]
            + direction[1] * direction[1]
            + direction[2] * direction[2])
            .sqrt();
        let lb = (to_obs[0] * to_obs[0] + to_obs[1] * to_obs[1] + to_obs[2] * to_obs[2]).sqrt();
        let raw = if la <= 1e-6 || lb <= 1e-6 {
            true
        } else {
            let dot =
                ((direction[0] * to_obs[0] + direction[1] * to_obs[1] + direction[2] * to_obs[2])
                    / (la * lb)) as f32;
            dot >= self.cone_half_angle_deg.to_radians().cos()
        };
        self.base.apply_inversion(raw)
    }
}
