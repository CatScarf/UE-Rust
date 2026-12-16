use crate::movie_scene_entity_ids::{FComponentMask, FComponentTypeID, FMovieSceneEntityID};
use crate::movie_scene_entity_mutations::FMovieSceneEntityMutation;
use crate::movie_scene_entity_system_types::FEntityComponentFilter;
use std::collections::HashMap;

/// Single ECS entity record stored by FEntityManager.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEntityRecord {
    pub id: FMovieSceneEntityID,
    pub mask: FComponentMask,
    pub scalar_components: HashMap<FComponentTypeID, f64>,
    pub object_components: HashMap<FComponentTypeID, u64>,
}

/// Sequencer ECS entity archetype manager matching UE 6 FEntityManager.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEntityManager {
    pub next_entity_id: u32,
    pub serial_number: u64,
    pub structure_mutation_locked: bool,
    pub entities: HashMap<FMovieSceneEntityID, FEntityRecord>,
}

impl FEntityManager {
    /// Allocate a new entity with component `mask` and return its FMovieSceneEntityID.
    pub fn allocate_entity(&mut self, mask: FComponentMask) -> FMovieSceneEntityID {
        let id = FMovieSceneEntityID(self.next_entity_id.max(1));
        self.next_entity_id = id.0.saturating_add(1);
        self.serial_number = self.serial_number.wrapping_add(1);
        self.entities.insert(
            id,
            FEntityRecord {
                id,
                mask,
                scalar_components: HashMap::new(),
                object_components: HashMap::new(),
            },
        );
        id
    }

    /// Free an entity by `id` and return true when it existed.
    pub fn free_entity(&mut self, id: FMovieSceneEntityID) -> bool {
        if self.entities.remove(&id).is_some() {
            self.serial_number = self.serial_number.wrapping_add(1);
            return true;
        }
        false
    }

    /// Set a scalar component value on `id` and set its archetype bit.
    pub fn set_scalar(&mut self, id: FMovieSceneEntityID, comp: FComponentTypeID, value: f64) {
        if let Some(rec) = self.entities.get_mut(&id) {
            rec.mask.set(comp);
            rec.scalar_components.insert(comp, value);
        }
    }

    /// Read a scalar component value from `id`.
    pub fn get_scalar(&self, id: FMovieSceneEntityID, comp: FComponentTypeID) -> Option<f64> {
        self.entities
            .get(&id)
            .and_then(|rec| rec.scalar_components.get(&comp).copied())
    }

    /// Apply structural `mutation` to every entity matching `filter`.
    pub fn mutate_all(
        &mut self,
        filter: &FEntityComponentFilter,
        mutation: &FMovieSceneEntityMutation,
    ) -> usize {
        let mut mutated = 0usize;
        for rec in self.entities.values_mut() {
            if filter.match_mask(rec.mask) {
                rec.mask = mutation.apply(rec.mask);
                mutated += 1;
            }
        }
        if mutated > 0 {
            self.serial_number = self.serial_number.wrapping_add(1);
        }
        mutated
    }

    /// Return all entity IDs matching `filter`.
    pub fn query(&self, filter: &FEntityComponentFilter) -> Vec<FMovieSceneEntityID> {
        let mut out: Vec<_> = self
            .entities
            .values()
            .filter(|rec| filter.match_mask(rec.mask))
            .map(|rec| rec.id)
            .collect();
        out.sort();
        out
    }
}
