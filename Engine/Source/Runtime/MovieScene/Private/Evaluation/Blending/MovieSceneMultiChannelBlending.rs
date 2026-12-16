use crate::movie_scene_accumulated_blend_state::FMovieSceneAccumulatedBlendState;

/// Multi-channel (e.g. XYZ vector / RGBA color) blend accumulator matching UE 6 TMultiChannelValue.
#[derive(Debug, Clone, PartialEq)]
pub struct FMovieSceneMultiChannelValue<const N: usize> {
    pub channels: [FMovieSceneAccumulatedBlendState; N],
    pub enabled_mask: u8,
}

impl<const N: usize> Default for FMovieSceneMultiChannelValue<N> {
    /// Initialize zeroed channels with empty mask.
    fn default() -> Self {
        Self {
            channels: [FMovieSceneAccumulatedBlendState::default(); N],
            enabled_mask: 0,
        }
    }
}

impl<const N: usize> FMovieSceneMultiChannelValue<N> {
    /// Accumulate absolute `value` with `weight` into channel `index`.
    pub fn add_channel_absolute(&mut self, index: usize, value: f64, weight: f64) {
        if index < N {
            self.channels[index].add_absolute(value, weight);
            self.enabled_mask |= 1u8 << index;
        }
    }

    /// Resolve all channels against `initial_values`.
    pub fn resolve(&self, initial_values: [f64; N]) -> [f64; N] {
        let mut out = initial_values;
        for (i, slot) in out.iter_mut().enumerate() {
            if (self.enabled_mask & (1u8 << i)) != 0 {
                *slot = self.channels[i].resolve(initial_values[i]);
            }
        }
        out
    }
}
