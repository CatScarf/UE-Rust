/// Mutual inclusivity rule linking ECS component types matching UE 6 FMovieSceneMutualComponentInclusivity.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneMutualComponentInclusivity {
    pub rules: Vec<(u32, u32)>,
}

impl FMovieSceneMutualComponentInclusivity {
    /// Register that presence of `trigger_component` implies `implied_component`.
    pub fn define_rule(&mut self, trigger_component: u32, implied_component: u32) {
        self.rules.push((trigger_component, implied_component));
    }

    /// Collect all component IDs implied by `present_components`.
    pub fn resolve_implied(&self, present_components: &[u32]) -> Vec<u32> {
        let mut out = Vec::new();
        for &(trigger, implied) in &self.rules {
            if present_components.contains(&trigger) && !out.contains(&implied) {
                out.push(implied);
            }
        }
        out
    }
}
