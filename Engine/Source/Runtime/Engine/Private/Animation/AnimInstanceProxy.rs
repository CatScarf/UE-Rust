use super::{FAnimGraphNode, FAnimNodeStateMachine, UAnimBlueprintGeneratedClass};
use crate::{
    anim_sequence::{FAnimSequenceInstance, UAnimSequence},
    blend_space::{FBlendSpaceInstance, UBlendSpace},
    bone_pose::FCSPose,
    reference_skeleton::FReferenceSkeleton,
};
use ue_core::transform::FTransform;

enum FPlayer {
    Sequence(Box<FAnimSequenceInstance>),
    Blend(Box<FBlendSpaceInstance>),
}

impl FPlayer {
    /// Query the current player length after weight interpolation.
    fn length(&self) -> f64 {
        match self {
            Self::Sequence(clip) => clip.sequence.length,
            Self::Blend(blend) => blend.duration(),
        }
    }

    /// Evaluate a player clock into the shared compact pose.
    fn evaluate(&mut self, time: f64, pose: &mut FCSPose<'_>) -> Result<(), String> {
        let phase = time / self.length();
        match self {
            Self::Sequence(clip) => clip
                .evaluate_pose(phase * clip.sequence.last_frame as f64, pose, true)
                .map_err(|e| format!("Sequence pose: {e}")),
            Self::Blend(blend) => blend
                .evaluate(phase, pose)
                .map_err(|e| format!("Blend pose: {e}")),
        }
    }
}

struct FPlayerState {
    player: FPlayer,
    time: f64,
    start: f64,
    rate: f64,
    looping: bool,
}

struct FMachineState {
    runtime: FAnimNodeStateMachine,
    sources: Vec<usize>,
    weights: Vec<f64>,
}

pub struct FAnimInstanceProxy {
    pub class: UAnimBlueprintGeneratedClass,
    machines: Vec<FMachineState>,
    players: Vec<Option<FPlayerState>>,
    contributions: Vec<f64>,
    scratch: Vec<FTransform>,
    accumulated: Vec<FTransform>,
}

impl FAnimInstanceProxy {
    /// Bind native animation players and cache the pose links of every state.
    pub fn bind(
        class: UAnimBlueprintGeneratedClass,
        reference: &FReferenceSkeleton,
        mut sequence: impl FnMut(&str) -> Result<UAnimSequence, String>,
        mut space: impl FnMut(&str) -> Result<UBlendSpace, String>,
    ) -> Result<Self, String> {
        let mut players = Vec::with_capacity(class.nodes.len());
        let mut machines = Vec::new();
        for node in &class.nodes {
            let FAnimGraphNode::Player(asset) = node else {
                players.push(None);
                continue;
            };
            let player = if let Some(input) = asset.parameters {
                let data =
                    space(&asset.package).map_err(|e| format!("Open {}: {e}", asset.package))?;
                if data.skeleton != class.skeleton {
                    return Err(format!("Blend skeleton mismatch on {}", asset.package));
                }
                let mut blend = data
                    .bind(reference, &mut sequence)
                    .map_err(|e| format!("Bind {}: {e}", asset.package))?;
                blend
                    .set_input(input, true)
                    .map_err(|e| format!("Initial blend inputs: {e}"))?;
                FPlayer::Blend(Box::new(blend))
            } else {
                let data =
                    sequence(&asset.package).map_err(|e| format!("Open {}: {e}", asset.package))?;
                if data.skeleton != class.skeleton {
                    return Err(format!("Sequence skeleton mismatch on {}", asset.package));
                }
                FPlayer::Sequence(Box::new(
                    data.bind(reference)
                        .map_err(|e| format!("Bind {}: {e}", asset.package))?,
                ))
            };
            let length = player.length();
            let start = if asset.parameters.is_some() {
                asset.start * length
            } else if asset.rate < 0. && asset.start == 0. {
                length
            } else {
                asset.start
            };
            let start = start.clamp(0., length);
            players.push(Some(FPlayerState {
                player,
                time: start,
                start,
                rate: asset.rate,
                looping: asset.looping,
            }));
        }
        for (index, data) in class.machines.iter().enumerate() {
            let (limit, skip) = class
                .nodes
                .iter()
                .find_map(|node| match node {
                    FAnimGraphNode::Machine {
                        index: i,
                        max_transitions,
                        skip_first,
                    } if *i == index => Some((*max_transitions, *skip_first)),
                    _ => None,
                })
                .ok_or_else(|| format!("Missing machine node {index}"))?;
            let mut sources = Vec::new();
            for state in 0..data.states.len() {
                sources.push(
                    class
                        .state_source(index, state)
                        .map_err(|e| format!("Link machine {index}: {e}"))?,
                )
            }
            let runtime = FAnimNodeStateMachine::new(data, limit, skip);
            let mut weights = vec![0.; sources.len()];
            runtime.contributions(&mut weights);
            machines.push(FMachineState {
                runtime,
                sources,
                weights,
            });
        }
        let contributions = vec![0.; players.len()];
        let scratch = vec![FTransform::identity(); reference.raw_count()];
        Ok(Self {
            class,
            machines,
            players,
            contributions,
            accumulated: scratch.clone(),
            scratch,
        })
    }

    /// Return the live active state, elapsed seconds and per-state contributions.
    pub fn state(&self, machine: usize) -> Option<(usize, f64, &[f64])> {
        let m = self.machines.get(machine)?;
        let (i, t) = m.runtime.current();
        Some((i, t, &m.weights))
    }

    /// Resolve nested entry states to an inspectable source player and its timebase.
    pub fn preview_source(
        &self,
        mut machine: usize,
        mut state: usize,
    ) -> Result<(usize, usize, f64), String> {
        for _ in 0..self.machines.len() {
            let node = self
                .class
                .state_source(machine, state)
                .map_err(|e| format!("Preview source: {e}"))?;
            if let Some(p) = &self.players[node] {
                let keys = match &p.player {
                    FPlayer::Sequence(clip) => clip.sequence.last_frame,
                    FPlayer::Blend(blend) => blend.last_frame(),
                };
                return Ok((node, keys, p.player.length()));
            }
            if let FAnimGraphNode::Machine { index, .. } = self.class.nodes[node] {
                machine = index;
                state = self.class.machines[index].initial;
            } else {
                return Err(format!("No player for node {node}"));
            }
        }
        Err("Recursive state preview".into())
    }

    /// Evaluate an authored player at a normalized source position without advancing the runtime.
    pub fn evaluate_player(
        &mut self,
        node: usize,
        phase: f64,
        pose: &mut FCSPose<'_>,
    ) -> Result<(), String> {
        let player = self
            .players
            .get_mut(node)
            .and_then(Option::as_mut)
            .ok_or_else(|| format!("Missing player {node}"))?;
        player
            .player
            .evaluate(phase.clamp(0., 1.) * player.player.length(), pose)
            .map_err(|e| format!("Player {node}: {e}"))
    }

    /// Report whether the previous state traversal contributed this player.
    pub(super) fn relevant(&self, node: usize) -> bool {
        self.contributions.get(node).is_some_and(|v| *v > 0.)
    }

    /// Apply graph inputs to a specific reflected BlendSpace player.
    pub fn set_blend_input(
        &mut self,
        node: usize,
        input: [f64; 2],
        snap: bool,
    ) -> Result<(), String> {
        let Some(FPlayerState {
            player: FPlayer::Blend(blend),
            ..
        }) = self.players.get_mut(node).and_then(Option::as_mut)
        else {
            return Err(format!("Not a blend player: {node}"));
        };
        blend
            .set_input(input, snap)
            .map_err(|e| format!("Node {node} input: {e}"))
    }

    /// Switch a preview machine without invoking its transition rules.
    pub fn force_state(&mut self, machine: usize, state: usize) -> Result<(), String> {
        let runtime = self
            .machines
            .get_mut(machine)
            .ok_or_else(|| format!("Missing machine {machine}"))?;
        runtime
            .runtime
            .force(state)
            .map_err(|e| format!("Force state {machine}: {e}"))?;
        runtime.runtime.contributions(&mut runtime.weights);
        if let Some(player) = &mut self.players[runtime.sources[state]] {
            player.time = player.start
        }
        Ok(())
    }

    /// Collect player weights once per graph tick, even when cached poses share a source.
    fn collect(&mut self, machine: usize, weight: f64, depth: usize) -> Result<(), String> {
        if depth >= self.machines.len() || depth >= 64 {
            return Err("Nested machine cycle or excessive depth".into());
        }
        for state in 0..self.machines[machine].weights.len() {
            let w = self.machines[machine].weights[state] * weight;
            if w <= 0. {
                continue;
            }
            let node = self.machines[machine].sources[state];
            match self.class.nodes[node] {
                FAnimGraphNode::Machine { index, .. } => self
                    .collect(index, w, depth + 1)
                    .map_err(|e| format!("Child {index}: {e}"))?,
                FAnimGraphNode::Player(_) => self.contributions[node] += w,
                _ => return Err(format!("Unknown pose source {node}")),
            }
        }
        Ok(())
    }

    /// Advance relevant machines and apply caller-supplied transition delegate results.
    pub fn update(
        &mut self,
        root: usize,
        delta: f64,
        mut rule: impl FnMut(usize) -> Option<bool>,
    ) -> Result<(), String> {
        if !delta.is_finite() || delta < 0. || root >= self.machines.len() {
            return Err(format!("Invalid update {root} at {delta}"));
        }
        let mut pending = vec![root];
        let mut updated = vec![false; self.machines.len()];
        while let Some(index) = pending.pop() {
            if std::mem::replace(&mut updated[index], true) {
                continue;
            }
            let data = &self.class.machines[index];
            let m = &mut self.machines[index];
            let source = m.sources[m.runtime.current().0];
            let remaining = self.players[source]
                .as_ref()
                .map(|p| p.player.length() - p.time);
            m.runtime
                .update(data, delta, remaining, &mut rule, |state| {
                    if (data.states[state].reset || m.weights[state] == 0.)
                        && let Some(p) = &mut self.players[m.sources[state]]
                    {
                        p.time = p.start
                    }
                });
            m.runtime.contributions(&mut m.weights);
            for (&node, &weight) in m.sources.iter().zip(&m.weights) {
                if weight > 0.
                    && let FAnimGraphNode::Machine { index, .. } = self.class.nodes[node]
                {
                    pending.push(index)
                }
            }
        }
        self.contributions.fill(0.);
        self.collect(root, 1., 0)
            .map_err(|e| format!("State output: {e}"))?;
        for (player, &weight) in self.players.iter_mut().zip(&self.contributions) {
            if weight <= 0. {
                continue;
            }
            let Some(p) = player else { continue };
            let phase = p.time / p.player.length();
            if let FPlayer::Blend(blend) = &mut p.player {
                blend.update_weights(delta);
                p.time = phase * blend.duration();
            }
            let length = p.player.length();
            let next = p.time + delta * p.rate;
            p.time = if p.looping {
                next.rem_euclid(length)
            } else {
                next.clamp(0., length)
            };
        }
        Ok(())
    }

    /// Evaluate the state machine output upstream of slots and procedural control rigs.
    pub fn evaluate_machine(&mut self, root: usize, pose: &mut FCSPose<'_>) -> Result<(), String> {
        if root >= self.machines.len() || pose.local_mut().len() != self.scratch.len() {
            return Err("Invalid output pose or machine".into());
        }
        self.contributions.fill(0.);
        self.collect(root, 1., 0)
            .map_err(|e| format!("Collect machine contributions: {e}"))?;
        let mut total = 0.;
        for (node, &weight) in self.contributions.iter().enumerate() {
            if weight <= 0. {
                continue;
            }
            let p = self.players[node]
                .as_mut()
                .ok_or_else(|| format!("No player at {node}"))?;
            p.player
                .evaluate(p.time, pose)
                .map_err(|e| format!("Evaluate node {node}: {e}"))?;
            if total == 0. {
                self.accumulated.copy_from_slice(pose.local_mut());
            } else {
                self.scratch.copy_from_slice(pose.local_mut());
                pose.blend(&self.accumulated, &self.scratch, weight / (total + weight))
                    .map_err(|e| format!("Blend state {node}: {e}"))?;
                self.accumulated.copy_from_slice(pose.local_mut());
            }
            total += weight;
        }
        if total <= 0. {
            return Err("No contributing animation".into());
        }
        Ok(())
    }
}
