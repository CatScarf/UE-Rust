use crate::movie_scene_accumulated_blend_state::FMovieSceneAccumulatedBlendState;
use crate::movie_scene_blender_system_types::{
    FMovieSceneBlendChannelID, FMovieSceneBlenderSystemID,
};
use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;

/// Multi-entity property blending ECS system matching UE 6 UMovieSceneBlenderSystem.
#[derive(Debug, Clone, PartialEq)]
pub struct UMovieSceneBlenderSystem {
    pub base: UMovieSceneEntitySystem,
    pub system_id: FMovieSceneBlenderSystemID,
    pub allocated_channels: Vec<bool>,
    pub blend_states: Vec<FMovieSceneAccumulatedBlendState>,
}

impl Default for UMovieSceneBlenderSystem {
    /// Initialize blender system in Evaluation phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("BlenderSystem", ESystemPhase::Evaluation),
            system_id: FMovieSceneBlenderSystemID(0),
            allocated_channels: Vec::new(),
            blend_states: Vec::new(),
        }
    }
}

impl UMovieSceneBlenderSystem {
    /// Allocate a free blend channel ID and return its handle.
    pub fn allocate_blend_channel(&mut self) -> FMovieSceneBlendChannelID {
        if let Some(idx) = self.allocated_channels.iter().position(|&used| !used) {
            self.allocated_channels[idx] = true;
            self.blend_states[idx] = FMovieSceneAccumulatedBlendState::default();
            return FMovieSceneBlendChannelID {
                system_id: self.system_id,
                channel_id: idx as u16,
            };
        }
        let idx = self.allocated_channels.len();
        self.allocated_channels.push(true);
        self.blend_states
            .push(FMovieSceneAccumulatedBlendState::default());
        FMovieSceneBlendChannelID {
            system_id: self.system_id,
            channel_id: idx as u16,
        }
    }

    /// Release a previously allocated blend channel ID.
    pub fn release_blend_channel(&mut self, channel: FMovieSceneBlendChannelID) {
        let idx = channel.channel_id as usize;
        if idx < self.allocated_channels.len() {
            self.allocated_channels[idx] = false;
        }
    }
}
