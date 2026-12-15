use signal_processing::lkfs_utils::tune_sliding_window_hop_size;
use signal_processing::viterbi::{
    FViterbi, IViterbiInitialProbability, IViterbiObservations, IViterbiTransitionProbability,
};

struct FTestObservations {
    emissions: Vec<[f32; 2]>,
}

impl IViterbiObservations for FTestObservations {
    /// Return two hidden states.
    fn get_num_states(&self) -> i32 {
        2
    }

    /// Return the number of emission timesteps.
    fn get_num_time_steps(&self) -> i32 {
        self.emissions.len() as i32
    }

    /// Return one emission log probability.
    fn get_emission_log_probability(&self, in_time_step: i32, in_state: i32) -> f32 {
        self.emissions
            .get(in_time_step as usize)
            .and_then(|row| row.get(in_state as usize))
            .copied()
            .unwrap_or(f32::NEG_INFINITY)
    }
}

struct FTestInitial {
    initial: [f32; 2],
}

impl IViterbiInitialProbability for FTestInitial {
    /// Return the initial log probability for a state.
    fn get_initial_log_probability(&self, in_state: i32) -> f32 {
        self.initial
            .get(in_state as usize)
            .copied()
            .unwrap_or(f32::NEG_INFINITY)
    }
}

struct FTestTransitions;

impl IViterbiTransitionProbability for FTestTransitions {
    /// Return a uniform transition log probability.
    fn get_transition_log_probability(
        &self,
        _in_time_step: i32,
        _in_previous_state: i32,
        _in_current_state: i32,
    ) -> f32 {
        0.0
    }
}

/// Verify Viterbi decoding and empty sequence behavior.
fn viterbi() -> Result<(), String> {
    let observations = FTestObservations {
        emissions: vec![[0.0, 0.0], [-5.0, 0.0]],
    };
    let initial = FTestInitial {
        initial: [0.0, -10.0],
    };
    let transitions = FTestTransitions;
    assert_eq!(
        FViterbi::decode(&observations, &initial, &transitions),
        vec![0, 1]
    );
    let empty = FTestObservations {
        emissions: Vec::new(),
    };
    assert!(FViterbi::decode(&empty, &initial, &transitions).is_empty());
    Ok(())
}

/// Verify loudness analysis window hop tuning.
fn lkfs_utils() -> Result<(), String> {
    assert_eq!(tune_sliding_window_hop_size(480, 1024), (480, 1));
    assert_eq!(tune_sliding_window_hop_size(1024, 2048), (512, 2));
    assert_eq!(tune_sliding_window_hop_size(1024, 1024), (256, 4));
    assert_eq!(tune_sliding_window_hop_size(0, 1024), (0, 0));
    Ok(())
}

/// Run all audio algorithm checks.
pub fn run() -> Result<(), String> {
    viterbi().map_err(|e| format!("Viterbi: {e}"))?;
    lkfs_utils().map_err(|e| format!("LKFS utilities: {e}"))?;
    Ok(())
}
