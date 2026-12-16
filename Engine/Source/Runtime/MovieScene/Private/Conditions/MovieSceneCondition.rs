/// Evaluation scope of a Sequencer condition matching UE 6 EMovieSceneConditionScope.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneConditionScope {
    #[default]
    Global = 0,
    Binding = 1,
    OwnerObject = 2,
}

/// Condition result check frequency matching UE 6 EMovieSceneConditionCheckFrequency.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneConditionCheckFrequency {
    #[default]
    Once = 0,
    OnTick = 1,
}

/// Conditional track/section evaluation gate matching UE 6 UMovieSceneCondition.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneCondition {
    pub invert: bool,
    pub editor_force_true: bool,
    pub scope: EMovieSceneConditionScope,
    pub check_frequency: EMovieSceneConditionCheckFrequency,
}

impl UMovieSceneCondition {
    /// Apply `invert` and `editor_force_true` to a raw boolean condition evaluation.
    pub fn evaluate_condition(&self, raw_value: bool) -> bool {
        if self.editor_force_true {
            return true;
        }
        if self.invert { !raw_value } else { raw_value }
    }
}
