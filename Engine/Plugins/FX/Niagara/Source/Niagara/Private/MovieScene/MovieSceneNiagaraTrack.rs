/// Base MovieScene Niagara section container matching UE `UMovieSceneNiagaraTrack`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneNiagaraTrack {
    pub sections: Vec<u64>,
    pub all_sections_removed_notifications: u32,
}

impl UMovieSceneNiagaraTrack {
    /// Add a section identifier to the track (`AddSection`).
    pub fn add_section(&mut self, section_id: u64) {
        self.sections.push(section_id);
    }

    /// Return all section identifiers (`GetAllSections`).
    pub fn get_all_sections(&self) -> &[u64] {
        &self.sections
    }

    /// Return true if `section_id` is contained in this track (`HasSection`).
    pub fn has_section(&self, section_id: u64) -> bool {
        self.sections.contains(&section_id)
    }

    /// Return true if the track contains no sections (`IsEmpty`).
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// Notify removal and clear all sections (`RemoveAllAnimationData`).
    pub fn remove_all_animation_data(&mut self) {
        self.all_sections_removed_notifications += 1;
        self.sections.clear();
    }

    /// Remove all occurrences of `section_id` (`RemoveSection`).
    pub fn remove_section(&mut self, section_id: u64) {
        self.sections.retain(|&id| id != section_id);
    }

    /// Remove section at `section_index` if in range (`RemoveSectionAt`).
    pub fn remove_section_at(&mut self, section_index: usize) -> Option<u64> {
        if section_index < self.sections.len() {
            Some(self.sections.remove(section_index))
        } else {
            None
        }
    }
}
