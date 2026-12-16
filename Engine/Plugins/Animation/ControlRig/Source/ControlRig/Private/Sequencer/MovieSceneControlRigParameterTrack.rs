use crate::movie_scene_control_rig_parameter_section::UMovieSceneControlRigParameterSection;
use crate::movie_scene_control_rig_parameter_template::FMovieSceneControlRigParameterTemplate;
use rig_vm::rig_vm_math_library::ERigVMEulerRotationOrder;
use std::collections::BTreeMap;

/// Per-control Euler rotation order entry matching UE 6 FControlRotationOrder.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FControlRotationOrder {
    pub rotation_order: ERigVMEulerRotationOrder,
}

/// MovieScene track animating a ControlRig via layered parameter sections matching UE 6 UMovieSceneControlRigParameterTrack.
#[derive(Debug, Default, Clone)]
pub struct UMovieSceneControlRigParameterTrack {
    pub track_name: String,
    pub control_rig_name: String,
    pub owns_control_rig: bool,
    pub sections: Vec<UMovieSceneControlRigParameterSection>,
    pub section_to_key_index: Option<usize>,
    pub controls_rotation_order: BTreeMap<String, FControlRotationOrder>,
}

impl UMovieSceneControlRigParameterTrack {
    /// Create a legacy evaluation template for the section at `section_index`.
    pub fn create_template_for_section(
        &self,
        section_index: usize,
    ) -> Option<FMovieSceneControlRigParameterTemplate> {
        let sec = self.sections.get(section_index)?;
        Some(FMovieSceneControlRigParameterTemplate::from_section(sec))
    }

    /// Create and append a new ControlRig parameter section starting at `start_frame`.
    pub fn create_control_rig_section(
        &mut self,
        start_frame: i32,
        control_rig_name: impl Into<String>,
        owns_control_rig: bool,
    ) -> usize {
        self.control_rig_name = control_rig_name.into();
        self.owns_control_rig = owns_control_rig;
        let sec = UMovieSceneControlRigParameterSection {
            start_frame,
            ..UMovieSceneControlRigParameterSection::default()
        };
        let idx = self.sections.len();
        self.sections.push(sec);
        idx
    }

    /// Remove all sections from this track.
    pub fn remove_all_animation_data(&mut self) {
        self.sections.clear();
        self.section_to_key_index = None;
    }

    /// Remove the section at `section_index`.
    pub fn remove_section_at(&mut self, section_index: usize) -> bool {
        if section_index >= self.sections.len() {
            return false;
        }
        self.sections.remove(section_index);
        if self.section_to_key_index == Some(section_index) {
            self.section_to_key_index = None;
        }
        true
    }

    /// Return true when the track contains no sections.
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// Rename a parameter across every section owned by this track.
    pub fn rename_parameter_name(&mut self, old_name: &str, new_name: &str) {
        for sec in &mut self.sections {
            if let Some(curve) = sec.scalar_parameters.remove(old_name) {
                sec.scalar_parameters.insert(new_name.to_string(), curve);
            }
            if let Some(info) = sec.channel_map.remove(old_name) {
                sec.channel_map.insert(new_name.to_string(), info);
            }
            for sp in &mut sec.space_channels {
                if sp.control_name == old_name {
                    sp.control_name = new_name.to_string();
                }
            }
            sec.recompute_controls_hash();
        }
    }

    /// Return indices of all sections whose frame range covers `frame`.
    pub fn find_all_sections(&self, frame: i32) -> Vec<usize> {
        self.sections
            .iter()
            .enumerate()
            .filter(|(_, s)| s.contains_frame(frame))
            .map(|(i, _)| i)
            .collect()
    }

    /// Return the first section index whose frame range covers `frame`.
    pub fn find_section(&self, frame: i32) -> Option<usize> {
        self.sections.iter().position(|s| s.contains_frame(frame))
    }

    /// Set the active keying section index if valid.
    pub fn set_section_to_key(&mut self, section_index: Option<usize>) {
        if let Some(idx) = section_index {
            if idx < self.sections.len() {
                self.section_to_key_index = Some(idx);
            }
        } else {
            self.section_to_key_index = None;
        }
    }
}
