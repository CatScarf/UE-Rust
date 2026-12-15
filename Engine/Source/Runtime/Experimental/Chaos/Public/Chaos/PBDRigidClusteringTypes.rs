/// Damage evaluation model used by rigid clustering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EDamageEvaluationModel {
    StrainFromDamageThreshold,
    StrainFromMaterialStrengthAndConnectivity,
}
