use ue_core::transform::FTransform;

/// World transform data source matching UE 6 URigVMWorldTransformDataSource.
#[derive(Debug, Clone)]
pub struct URigVMWorldTransformDataSource {
    world_transform: FTransform,
}

impl Default for URigVMWorldTransformDataSource {
    /// Construct a world transform data source initialized to identity.
    fn default() -> Self {
        Self::new(FTransform::identity())
    }
}

impl URigVMWorldTransformDataSource {
    /// Data source registry key matching URigVMWorldTransformDataSource::Key.
    pub const KEY: &'static str = "OwnerWorldTransform";

    /// Construct a data source with an explicit world-space transform.
    pub const fn new(world_transform: FTransform) -> Self {
        Self { world_transform }
    }

    /// Return the stored world-space transform.
    pub const fn world_transform(&self) -> &FTransform {
        &self.world_transform
    }

    /// Update the stored world-space transform.
    pub fn set_world_transform(&mut self, world_transform: FTransform) {
        self.world_transform = world_transform;
    }
}
