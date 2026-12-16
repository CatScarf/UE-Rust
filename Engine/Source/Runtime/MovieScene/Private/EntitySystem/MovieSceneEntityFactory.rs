use crate::movie_scene_entity_ids::{FComponentMask, FComponentTypeID};

/// Mutual component parent-child attachment rule matching UE 6 FEntityFactories.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEntityFactories {
    pub child_initializers: Vec<(FComponentTypeID, FComponentTypeID)>,
}

impl FEntityFactories {
    /// Define a parent-to-child component copy rule.
    pub fn define_child_component(
        &mut self,
        parent_comp: FComponentTypeID,
        child_comp: FComponentTypeID,
    ) {
        self.child_initializers.push((parent_comp, child_comp));
    }

    /// Derive child archetype mask from `parent_mask`.
    pub fn compute_child_mask(&self, parent_mask: FComponentMask) -> FComponentMask {
        let mut out = FComponentMask::default();
        for &(p, c) in &self.child_initializers {
            if parent_mask.contains(p) {
                out.set(c);
            }
        }
        out
    }
}
