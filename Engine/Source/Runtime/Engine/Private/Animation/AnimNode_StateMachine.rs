use super::{FAnimGraphNode, FFields};

pub struct FBakedStateExitTransition {
    pub rule: usize,
    pub transition: usize,
    pub desired: bool,
    pub automatic: bool,
    pub trigger: f64,
}

pub struct FBakedAnimationState {
    pub name: String,
    pub root: usize,
    pub exits: Vec<FBakedStateExitTransition>,
    pub reset: bool,
}

pub struct FAnimationTransitionBetweenStates {
    pub previous: usize,
    pub next: usize,
    pub duration: f64,
    pub cubic: bool,
}

pub struct FBakedAnimationStateMachine {
    pub name: String,
    pub initial: usize,
    pub states: Vec<FBakedAnimationState>,
    pub transitions: Vec<FAnimationTransitionBetweenStates>,
}

impl FBakedAnimationStateMachine {
    /// Baked property indices count backwards from the last generated anim node.
    fn node(fields: &FFields<'_, '_>, key: &str, count: usize) -> Result<usize, String> {
        let index = fields.index(key).map_err(|e| format!("Baked node: {e}"))?;
        count
            .checked_sub(index + 1)
            .ok_or_else(|| format!("Invalid {key} {index} in {count} nodes"))
    }

    /// Resolve the transition table before validating each state's ordered exit rules.
    pub(super) fn read(fields: &FFields<'_, '_>, nodes: &[FAnimGraphNode]) -> Result<Self, String> {
        let name = fields
            .name("MachineName")
            .map_err(|e| format!("Machine name: {e}"))?;
        let initial = fields
            .index("InitialState")
            .map_err(|e| format!("Initial state: {e}"))?;
        let rows = fields
            .rows("States", "BakedAnimationState")
            .map_err(|e| format!("State array: {e}"))?;
        if initial >= rows.len() {
            return Err(format!("Invalid entry {initial} in {name}"));
        }
        let mut transitions = Vec::new();
        for row in fields
            .rows("Transitions", "AnimationTransitionBetweenStates")
            .map_err(|e| format!("Transitions: {e}"))?
        {
            let f = FFields {
                pkg: fields.pkg,
                tags: &row,
            };
            let previous = f
                .index("PreviousState")
                .map_err(|e| format!("Previous state: {e}"))?;
            let next = f
                .index("NextState")
                .map_err(|e| format!("Next state: {e}"))?;
            if previous >= rows.len() || next >= rows.len() {
                return Err(format!("Invalid transition {previous} to {next}"));
            }
            let duration = f
                .real("CrossfadeDuration")
                .map_err(|e| format!("Crossfade: {e}"))?;
            let mode = f
                .name("BlendMode")
                .map_err(|e| format!("Transition blend: {e}"))?;
            let logic = f
                .name("LogicType")
                .map_err(|e| format!("Transition logic: {e}"))?;
            if !logic.ends_with("TLT_StandardBlend")
                || !(mode.ends_with("::Cubic") || mode.ends_with("::Linear"))
            {
                return Err(format!("Unsupported {logic} with {mode}"));
            }
            transitions.push(FAnimationTransitionBetweenStates {
                previous,
                next,
                duration,
                cubic: mode.ends_with("::Cubic"),
            });
        }
        let mut states = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            let f = FFields {
                pkg: fields.pkg,
                tags: row,
            };
            let state = Self::state(&f, i, nodes, &transitions)
                .map_err(|e| format!("State {i} of {name}: {e}"))?;
            states.push(state)
        }
        Ok(Self {
            name,
            initial,
            states,
            transitions,
        })
    }

    /// Validate rule references against the node kind and transition source.
    fn state(
        fields: &FFields<'_, '_>,
        index: usize,
        nodes: &[FAnimGraphNode],
        transitions: &[FAnimationTransitionBetweenStates],
    ) -> Result<FBakedAnimationState, String> {
        let name = fields
            .name("StateName")
            .map_err(|e| format!("State label: {e}"))?;
        if fields
            .flag("bIsAConduit")
            .map_err(|e| format!("Conduit flag: {e}"))?
        {
            return Err(format!("Conduit {name} is unsupported"));
        }
        let reset = fields
            .flag("bAlwaysResetOnEntry")
            .map_err(|e| format!("Reset on entry: {e}"))?;
        let root = Self::node(fields, "StateRootNodeIndex", nodes.len())
            .map_err(|e| format!("State result: {e}"))?;
        if !matches!(&nodes[root],FAnimGraphNode::Link{kind,..} if kind=="AnimNode_StateResult") {
            return Err(format!("Invalid state result {root}"));
        }
        let mut exits = Vec::new();
        for row in fields
            .rows("Transitions", "BakedStateExitTransition")
            .map_err(|e| format!("State exits: {e}"))?
        {
            let f = FFields {
                pkg: fields.pkg,
                tags: &row,
            };
            let rule = Self::node(&f, "CanTakeDelegateIndex", nodes.len())
                .map_err(|e| format!("Rule: {e}"))?;
            if !matches!(nodes[rule], FAnimGraphNode::Rule) {
                return Err(format!("Invalid rule {rule}"));
            }
            let transition = f
                .index("TransitionIndex")
                .map_err(|e| format!("Exit edge: {e}"))?;
            if transitions
                .get(transition)
                .is_none_or(|edge| edge.previous != index)
            {
                return Err(format!("Invalid exit edge {transition}"));
            }
            let desired = f
                .flag("bDesiredTransitionReturnValue")
                .map_err(|e| format!("Rule polarity: {e}"))?;
            let automatic = f
                .flag("bAutomaticRemainingTimeRule")
                .map_err(|e| format!("Automatic rule: {e}"))?;
            let trigger = f
                .real("AutomaticRuleTriggerTime")
                .map_err(|e| format!("Trigger time: {e}"))?;
            if f.name("SyncGroupNameToRequireValidMarkersRule")
                .map_err(|e| format!("Rule synchronization: {e}"))?
                != "None"
            {
                return Err("Marker-gated exits need a sync group".into());
            }
            exits.push(FBakedStateExitTransition {
                rule,
                transition,
                desired,
                automatic,
                trigger,
            });
        }
        Ok(FBakedAnimationState {
            name,
            root,
            reset,
            exits,
        })
    }
}

struct FActiveTransition {
    target: usize,
    elapsed: f64,
    duration: f64,
    cubic: bool,
}

pub struct FAnimNodeStateMachine {
    state: usize,
    elapsed: f64,
    weights: Vec<f64>,
    active: Vec<FActiveTransition>,
    first: bool,
    limit: usize,
    skip_first: bool,
}

impl FAnimNodeStateMachine {
    /// Initialize a baked state machine at its authored entry point.
    pub(super) fn new(data: &FBakedAnimationStateMachine, limit: usize, skip_first: bool) -> Self {
        let mut weights = vec![0.; data.states.len()];
        weights[data.initial] = 1.;
        Self {
            state: data.initial,
            elapsed: 0.,
            weights,
            active: Vec::new(),
            first: true,
            limit,
            skip_first,
        }
    }

    /// Return the current state and time since entry.
    pub fn current(&self) -> (usize, f64) {
        (self.state, self.elapsed)
    }

    /// Set a debug preview state and discard previous crossfades.
    pub(super) fn force(&mut self, index: usize) -> Result<(), String> {
        if index >= self.weights.len() {
            return Err(format!("Unknown debug state {index}"));
        }
        self.state = index;
        self.elapsed = 0.;
        self.active.clear();
        self.weights.fill(0.);
        self.weights[index] = 1.;
        self.first = false;
        Ok(())
    }

    /// Evaluate exits in baked priority order, including time-remaining automatic rules.
    pub(super) fn update(
        &mut self,
        description: &FBakedAnimationStateMachine,
        delta: f64,
        remaining: Option<f64>,
        mut rule: impl FnMut(usize) -> Option<bool>,
        mut entered: impl FnMut(usize),
    ) {
        let mut visited = Vec::new();
        for _ in 0..self.limit.max(1) {
            let state = &description.states[self.state];
            let choice = state.exits.iter().find_map(|exit| {
                let edge = &description.transitions[exit.transition];
                if visited.contains(&edge.next) || edge.next == self.state {
                    return None;
                }
                let (result, adjustment) = if exit.automatic {
                    let left = remaining.filter(|_| visited.is_empty())?;
                    let trigger = if exit.trigger >= 0. {
                        exit.trigger
                    } else {
                        edge.duration
                    };
                    (left <= trigger, (trigger - left).max(0.))
                } else {
                    (rule(exit.rule)?, 0.)
                };
                (result == exit.desired).then_some((edge, adjustment))
            });
            let Some((edge, adjustment)) = choice else {
                break;
            };
            visited.push(self.state);
            let duration = (edge.duration - adjustment).max(0.);
            if self.active.is_empty() {
                self.weights.fill(0.);
                self.weights[self.state] = 1.
            }
            self.state = edge.next;
            self.elapsed = 0.;
            entered(self.state);
            if duration <= 0. || (self.first && self.skip_first) {
                self.active.clear();
                self.weights.fill(0.);
                self.weights[self.state] = 1.;
            } else {
                self.active.push(FActiveTransition {
                    target: self.state,
                    elapsed: 0.,
                    duration,
                    cubic: edge.cubic,
                });
            }
        }
        self.first = false;
        self.elapsed += delta;
        self.blend(delta);
    }

    /// Compose overlapping transitions and drop the predecessors of a completed fade.
    fn blend(&mut self, delta: f64) {
        if self.active.is_empty() {
            return;
        }
        for transition in &mut self.active {
            transition.elapsed += delta
        }
        if let Some(last) = self.active.iter().rposition(|t| t.elapsed >= t.duration) {
            self.weights.fill(0.);
            self.weights[self.active[last].target] = 1.;
            self.active.drain(..=last);
        }
    }

    /// Reconstruct the current blend from the retained source and ordered alpha ramps.
    pub(super) fn contributions(&self, out: &mut [f64]) {
        out.copy_from_slice(&self.weights);
        for transition in &self.active {
            let mut alpha = (transition.elapsed / transition.duration).clamp(0., 1.);
            if transition.cubic {
                alpha = alpha * alpha * (3. - 2. * alpha)
            }
            for value in out.iter_mut() {
                *value *= 1. - alpha
            }
            out[transition.target] += alpha;
        }
    }
}
