use crate::movie_scene_entity_ids::FComponentTypeID;

/// Metadata for a registered ECS component type matching UE 6 FComponentTypeInfo.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FComponentTypeInfo {
    pub id: FComponentTypeID,
    pub debug_name: String,
    pub size_bytes: usize,
    pub is_tag: bool,
    pub preserve_on_unlink: bool,
}

/// Central ECS component type registry matching UE 6 FComponentRegistry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FComponentRegistry {
    pub components: Vec<FComponentTypeInfo>,
}

impl FComponentRegistry {
    /// Register a new component type and return its assigned FComponentTypeID.
    pub fn register_component(
        &mut self,
        debug_name: impl Into<String>,
        size_bytes: usize,
        is_tag: bool,
    ) -> FComponentTypeID {
        let id = FComponentTypeID(self.components.len() as u16);
        self.components.push(FComponentTypeInfo {
            id,
            debug_name: debug_name.into(),
            size_bytes,
            is_tag,
            preserve_on_unlink: false,
        });
        id
    }

    /// Look up component metadata by `id`.
    pub fn get_info(&self, id: FComponentTypeID) -> Option<&FComponentTypeInfo> {
        self.components.get(id.0 as usize)
    }
}
