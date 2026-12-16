use crate::compiled_data::FNiagaraVariableBase;

/// Base MovieScene parameter track holding a Niagara parameter (`UMovieSceneNiagaraParameterTrack`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneNiagaraParameterTrack {
    pub parameter: FNiagaraVariableBase,
}

impl UMovieSceneNiagaraParameterTrack {
    /// Return tracked Niagara parameter (`GetParameter`).
    pub fn get_parameter(&self) -> &FNiagaraVariableBase {
        &self.parameter
    }

    /// Assign tracked Niagara parameter (`SetParameter`).
    pub fn set_parameter(&mut self, parameter: FNiagaraVariableBase) {
        self.parameter = parameter;
    }
}
