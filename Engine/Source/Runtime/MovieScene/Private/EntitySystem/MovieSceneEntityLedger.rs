use crate::movie_scene_entity_ids::FMovieSceneEntityID;
use std::collections::HashMap;

/// Imported entity ownership ledger per sequence instance matching UE 6 FEntityLedger.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEntityLedger {
    pub imported_entities: HashMap<u64, FMovieSceneEntityID>,
    pub one_shot_entities: Vec<FMovieSceneEntityID>,
}

impl FEntityLedger {
    /// Record an imported entity mapped by `entity_key`.
    pub fn track_entity(&mut self, entity_key: u64, entity_id: FMovieSceneEntityID) {
        self.imported_entities.insert(entity_key, entity_id);
    }

    /// Unlink and return all currently tracked entities.
    pub fn unlink_everything(&mut self) -> Vec<FMovieSceneEntityID> {
        let mut out: Vec<_> = self.imported_entities.drain().map(|(_, id)| id).collect();
        out.append(&mut self.one_shot_entities);
        out
    }
}
