use std::any::Any;
use std::sync::Arc;

/// A request to publish data into a Niagara data channel.
pub struct FNiagaraDataChannelPublishRequest {
    pub data: Option<Arc<dyn Any + Send + Sync>>,
    pub game_data: Option<Arc<dyn Any + Send + Sync>>,
    pub b_visible_to_game: bool,
    pub b_visible_to_cpu_sims: bool,
    pub b_visible_to_gpu_sims: bool,
    pub lwc_tile: [f32; 3],
    pub debug_source: String,
}

impl Default for FNiagaraDataChannelPublishRequest {
    /// Create an empty, invisible publish request.
    fn default() -> Self {
        Self {
            data: None,
            game_data: None,
            b_visible_to_game: false,
            b_visible_to_cpu_sims: false,
            b_visible_to_gpu_sims: false,
            lwc_tile: [0.0; 3],
            debug_source: String::new(),
        }
    }
}

impl FNiagaraDataChannelPublishRequest {
    /// Create a request carrying only simulation data.
    pub fn new(data: Option<Arc<dyn Any + Send + Sync>>) -> Self {
        Self {
            data,
            ..Self::default()
        }
    }

    /// Create a request with explicit visibility flags and LWC tile.
    pub fn with_visibility(
        data: Option<Arc<dyn Any + Send + Sync>>,
        b_visible_to_game: bool,
        b_visible_to_cpu_sims: bool,
        b_visible_to_gpu_sims: bool,
        lwc_tile: [f32; 3],
    ) -> Self {
        Self {
            data,
            b_visible_to_game,
            b_visible_to_cpu_sims,
            b_visible_to_gpu_sims,
            lwc_tile,
            ..Self::default()
        }
    }
}
