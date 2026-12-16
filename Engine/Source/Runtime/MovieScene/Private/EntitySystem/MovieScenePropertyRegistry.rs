use crate::movie_scene_entity_ids::FComponentTypeID;
use crate::movie_scene_property_system_types::{FCompositePropertyTypeID, FPropertyDefinition};

/// Registry of ECS-animated property definitions matching UE 6 FPropertyRegistry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FPropertyRegistry {
    pub properties: Vec<FPropertyDefinition>,
}

impl FPropertyRegistry {
    /// Register a new animated property definition and return its FCompositePropertyTypeID.
    pub fn define_property(
        &mut self,
        property_name: impl Into<String>,
        property_tag: FComponentTypeID,
        result_component: FComponentTypeID,
        composite_size: usize,
    ) -> FCompositePropertyTypeID {
        let id = FCompositePropertyTypeID(self.properties.len() as u32);
        self.properties.push(FPropertyDefinition {
            property_type_id: id,
            property_name: property_name.into(),
            property_tag,
            result_component,
            composite_size,
        });
        id
    }

    /// Retrieve property definition by ID.
    pub fn get_definition(&self, id: FCompositePropertyTypeID) -> Option<&FPropertyDefinition> {
        self.properties.get(id.0 as usize)
    }
}
