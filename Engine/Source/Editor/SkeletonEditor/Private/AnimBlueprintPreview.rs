use super::{EPersonaAction as Op, FSkeletonEditor};
use slate::SCanvas;
use slate_core::Rect;
use std::path::PathBuf;
use ue_engine::{
    anim_blueprint_generated_class::{FAnimInstanceProxy, UAnimBlueprintGeneratedClass},
    bone_pose::FCSPose,
    reference_skeleton::FReferenceSkeleton,
};

struct FPreviewState {
    name: String,
    machine: usize,
    state: usize,
    player: usize,
    keys: usize,
    duration: f64,
}

pub(super) struct FAnimBlueprintPreview {
    proxy: FAnimInstanceProxy,
    choices: Vec<FPreviewState>,
    selected: usize,
}

impl FAnimBlueprintPreview {
    /// Resolve animation references through the same project mounts as the owning blueprint.
    pub fn open(
        data: UAnimBlueprintGeneratedClass,
        reference: &FReferenceSkeleton,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        let locate = |package: &str| {
            resolve(package)
                .map_err(|e| format!("Animation mount: {e}"))?
                .ok_or_else(|| format!("Missing {package}"))
        };
        let proxy = FAnimInstanceProxy::bind(
            data,
            reference,
            |package| {
                let path = locate(package).map_err(|e| format!("Clip path: {e}"))?;
                FSkeletonEditor::read(&path, ue_engine::anim_sequence::UAnimSequence::read)
                    .map_err(|e| format!("Animation {package}: {e}"))
            },
            |package| {
                let path = locate(package).map_err(|e| format!("Blend path: {e}"))?;
                FSkeletonEditor::read(&path, ue_engine::blend_space::UBlendSpace::read)
                    .map_err(|e| format!("Blend space {package}: {e}"))
            },
        )
        .map_err(|e| format!("Bind animation graph: {e}"))?;
        let mut choices = Vec::new();
        for (machine, data) in proxy.class.machines.iter().enumerate() {
            for (state, entry) in data.states.iter().enumerate() {
                let (player, keys, duration) = proxy
                    .preview_source(machine, state)
                    .map_err(|e| format!("State {}: {e}", entry.name))?;
                choices.push(FPreviewState {
                    name: format!("{} / {}", data.name, entry.name),
                    machine,
                    state,
                    player,
                    keys,
                    duration,
                });
            }
        }
        let initial = proxy
            .class
            .machines
            .first()
            .ok_or("No state machines in animation graph")?
            .initial;
        let mut result = Self {
            proxy,
            choices,
            selected: initial,
        };
        result
            .select(0)
            .map_err(|e| format!("Initial state: {e}"))?;
        Ok(result)
    }

    /// Select an explicit debug state without modifying the authored transition rules.
    pub fn select(&mut self, step: i32) -> Result<(), String> {
        let next =
            (self.selected as i64 + i64::from(step)).rem_euclid(self.choices.len() as i64) as usize;
        let choice = &self.choices[next];
        self.proxy
            .force_state(choice.machine, choice.state)
            .map_err(|e| format!("Select {}: {e}", choice.name))?;
        self.selected = next;
        Ok(())
    }

    /// Return the selected player's final source key.
    pub fn keys(&self) -> usize {
        self.choices[self.selected].keys
    }

    /// Convert wall time to source frames for inspection of the state asset.
    pub fn advance(&self, seconds: f64) -> f64 {
        let choice = &self.choices[self.selected];
        seconds * choice.keys as f64 / choice.duration
    }

    /// Evaluate only the selected state's source, without downstream graph modifiers.
    pub fn evaluate(&mut self, frame: f64, pose: &mut FCSPose<'_>) -> Result<(), String> {
        let choice = &self.choices[self.selected];
        self.proxy
            .evaluate_player(choice.player, frame / choice.keys.max(1) as f64, pose)
            .map_err(|e| format!("Preview {}: {e}", choice.name))
    }

    /// Draw a state selector above the frame scrubber.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, rect: Rect, action: fn(Op) -> A) {
        let w = rect.height().min(rect.width() / 3);
        let left = Rect::new(rect.min.x, rect.min.y, rect.min.x + w, rect.max.y);
        let right = Rect::new(rect.max.x - w, rect.min.y, rect.max.x, rect.max.y);
        let label = Rect::new(left.max.x, rect.min.y, right.min.x, rect.max.y);
        for (region, step, brush) in [
            (left, -1, "Icons.ArrowLeft"),
            (right, 1, "Icons.ArrowRight"),
        ] {
            ui.legend_button(region, brush, action(Op::State(step)), false, || {
                let i =
                    (self.selected as i64 + i64::from(step)).rem_euclid(self.choices.len() as i64);
                self.choices[i as usize].name.clone()
            });
        }
        ui.label(
            label,
            &self.choices[self.selected].name,
            slate_core::font::FSlateFontInfo::NORMAL,
            slate::FG,
        );
    }
}
