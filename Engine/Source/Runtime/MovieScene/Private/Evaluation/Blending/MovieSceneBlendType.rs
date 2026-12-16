use crate::movie_scene_section::EMovieSceneBlendType;

/// Bitmask of supported section blend modes matching UE 6 FOptionalMovieSceneBlendType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FOptionalMovieSceneBlendType {
    pub blend_type: EMovieSceneBlendType,
    pub is_valid: bool,
}

impl FOptionalMovieSceneBlendType {
    /// Wrap a valid blend type.
    pub fn some(blend_type: EMovieSceneBlendType) -> Self {
        Self {
            blend_type,
            is_valid: true,
        }
    }
}
