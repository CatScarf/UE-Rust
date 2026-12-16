use crate::movie_scene_entity_ids::FComponentTypeID;

/// Property type handle registered in FPropertyRegistry matching UE 6 FCompositePropertyTypeID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FCompositePropertyTypeID(pub u32);

/// Descriptor mapping a property name to its ECS tag and value components matching UE 6 FPropertyDefinition.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FPropertyDefinition {
    pub property_type_id: FCompositePropertyTypeID,
    pub property_name: String,
    pub property_tag: FComponentTypeID,
    pub result_component: FComponentTypeID,
    pub composite_size: usize,
}
