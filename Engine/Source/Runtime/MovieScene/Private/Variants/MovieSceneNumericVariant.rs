/// Tagged numeric variant storing either literal f64 or custom getter ID matching UE 6 FMovieSceneNumericVariant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FMovieSceneNumericVariant {
    Literal(f64),
    CustomGetter(u64),
}

impl Default for FMovieSceneNumericVariant {
    /// Default numeric variant holds literal `0.0`.
    fn default() -> Self {
        Self::Literal(0.0)
    }
}

impl FMovieSceneNumericVariant {
    /// Return literal value when not backed by a custom getter.
    pub fn as_literal(self) -> Option<f64> {
        match self {
            Self::Literal(v) => Some(v),
            Self::CustomGetter(_) => None,
        }
    }
}
