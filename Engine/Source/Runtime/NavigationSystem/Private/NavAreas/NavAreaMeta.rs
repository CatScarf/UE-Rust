use crate::nav_areas_nav_area::UNavArea;

/// Meta navigation area base resolved per agent during navmesh generation matching UE 6 UNavAreaMeta.
#[derive(Debug, Clone, PartialEq)]
pub struct UNavAreaMeta {
    pub base: UNavArea,
}

impl Default for UNavAreaMeta {
    /// Construct a base meta area definition.
    fn default() -> Self {
        Self {
            base: UNavArea {
                class_name: "NavAreaMeta".to_string(),
                ..UNavArea::default()
            },
        }
    }
}

impl UNavAreaMeta {
    /// Resolve the concrete area class name for `agent_index` (defaults to `"NavArea_Default"`).
    pub fn pick_area_class(&self, _agent_index: usize) -> &str {
        "NavArea_Default"
    }
}
