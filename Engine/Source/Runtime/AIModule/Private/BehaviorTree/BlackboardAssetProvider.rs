use crate::blackboard_data::UBlackboardData;

/// Interface for assets exposing a blackboard schema matching UE 6 IBlackboardAssetProvider.
pub trait IBlackboardAssetProvider {
    /// Return the associated blackboard schema asset, if any.
    fn get_blackboard_asset(&self) -> Option<&UBlackboardData>;
}
