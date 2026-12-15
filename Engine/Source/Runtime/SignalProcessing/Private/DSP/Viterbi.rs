/// Interface supplying state count, timestep count and emission log probabilities.
pub trait IViterbiObservations {
    /// Return the number of hidden states.
    fn get_num_states(&self) -> i32;

    /// Return the number of time steps.
    fn get_num_time_steps(&self) -> i32;

    /// Return the emission log probability for a state and timestep.
    fn get_emission_log_probability(&self, in_time_step: i32, in_state: i32) -> f32;
}

/// Interface supplying initial state log probabilities.
pub trait IViterbiInitialProbability {
    /// Return the initial log probability for a state.
    fn get_initial_log_probability(&self, in_state: i32) -> f32;
}

/// Interface supplying transition log probabilities.
pub trait IViterbiTransitionProbability {
    /// Return the log probability of transitioning between two states.
    fn get_transition_log_probability(
        &self,
        in_time_step: i32,
        in_previous_state: i32,
        in_current_state: i32,
    ) -> f32;
}

/// Viterbi sequence decoder over log-domain probabilities.
pub struct FViterbi;

impl FViterbi {
    /// Decode the most likely state sequence for the supplied observations.
    pub fn decode(
        observations: &dyn IViterbiObservations,
        initial_probability: &dyn IViterbiInitialProbability,
        transition_probability: &dyn IViterbiTransitionProbability,
    ) -> Vec<i32> {
        let num_states = observations.get_num_states();
        let num_time_steps = observations.get_num_time_steps();
        if num_states < 1 || num_time_steps < 1 {
            return Vec::new();
        }
        let num_states = num_states as usize;
        let mut backtrack: Vec<Vec<i32>> = Vec::new();
        let mut max_indices = vec![0i32; num_states];
        let mut storage_odd = vec![0.0f32; num_states];
        let mut storage_even = vec![0.0f32; num_states];
        for (state, slot) in storage_even.iter_mut().enumerate() {
            *slot = initial_probability.get_initial_log_probability(state as i32)
                + observations.get_emission_log_probability(0, state as i32);
        }
        for time_step in 1..num_time_steps {
            let is_odd = (time_step & 1) != 0;
            let (previous, current) = if is_odd {
                (&storage_even, &mut storage_odd)
            } else {
                (&storage_odd, &mut storage_even)
            };
            for (current_state, (current_slot, index_slot)) in
                current.iter_mut().zip(max_indices.iter_mut()).enumerate()
            {
                let emit_log_prob =
                    observations.get_emission_log_probability(time_step, current_state as i32);
                let mut max_value = previous[0]
                    + transition_probability.get_transition_log_probability(
                        time_step,
                        0,
                        current_state as i32,
                    )
                    + emit_log_prob;
                let mut max_index = 0i32;
                for (previous_state, previous_value) in previous.iter().enumerate().skip(1) {
                    let value = *previous_value
                        + transition_probability.get_transition_log_probability(
                            time_step,
                            previous_state as i32,
                            current_state as i32,
                        )
                        + emit_log_prob;
                    if value > max_value {
                        max_value = value;
                        max_index = previous_state as i32;
                    }
                }
                *current_slot = max_value;
                *index_slot = max_index;
            }
            backtrack.push(max_indices.clone());
        }
        let final_storage = if (num_time_steps & 1) != 0 {
            &storage_even
        } else {
            &storage_odd
        };
        let mut max_value = final_storage[0];
        let mut max_index = 0i32;
        for (state, value) in final_storage.iter().enumerate().skip(1) {
            if *value > max_value {
                max_value = *value;
                max_index = state as i32;
            }
        }
        let mut state_sequence = vec![max_index];
        for time_step in (0..(num_time_steps - 1)).rev() {
            let last_state = match state_sequence.last() {
                Some(state) => *state,
                None => break,
            };
            let previous_state = backtrack
                .get(time_step as usize)
                .and_then(|row| row.get(last_state as usize))
                .copied()
                .unwrap_or(0);
            state_sequence.push(previous_state);
        }
        state_sequence.reverse();
        state_sequence
    }
}
