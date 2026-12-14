use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;
#[path = "ExposedValueHandler.rs"]
mod access;
#[path = "AnimNode_CopyPoseFromMesh.rs"]
mod copy_pose;
pub use copy_pose::FAnimNodeCopyPoseFromMesh;
#[path = "AnimInstance.rs"]
mod animation;
#[path = "AnimNode_StateMachine.rs"]
mod state;
pub use animation::{FAnimMovementSnapshot, UAnimInstance};
pub use state::{
    FAnimNodeStateMachine, FAnimationTransitionBetweenStates, FBakedAnimationState,
    FBakedAnimationStateMachine, FBakedStateExitTransition,
};
#[path = "AnimInstanceProxy.rs"]
mod instance;
pub use instance::FAnimInstanceProxy;

struct FFields<'a, 'b> {
    pkg: &'b FPackage,
    tags: &'b [FPropertyTag<'a>],
}

impl<'a> FFields<'a, '_> {
    /// Find a reflected field in the current struct or export.
    fn get(&self, key: &str) -> Result<&FPropertyTag<'a>, String> {
        self.tags
            .iter()
            .find(|t| t.name == key)
            .ok_or_else(|| format!("Missing {key}"))
    }

    /// Decode a signed integer or local package index.
    fn int(&self, key: &str) -> Result<i32, String> {
        let field = self.get(key).map_err(|e| format!("Integer field: {e}"))?;
        Ok(i32::from_le_bytes(
            field
                .data
                .try_into()
                .map_err(|e| format!("Bad {key}: {e}"))?,
        ))
    }

    /// Keep negative sentinels out of required node and state indices.
    fn index(&self, key: &str) -> Result<usize, String> {
        let value = self.int(key).map_err(|e| format!("Index field: {e}"))?;
        usize::try_from(value).map_err(|e| format!("Negative {key}={value}: {e}"))
    }

    /// Decode finite player rates and transition timing values.
    fn real(&self, key: &str) -> Result<f64, String> {
        let bits = self.int(key).map_err(|e| format!("Float field: {e}"))?;
        let value = f32::from_bits(bits as u32);
        if !value.is_finite() {
            return Err(format!("Nonfinite {key}"));
        }
        Ok(f64::from(value))
    }

    /// Read the value bit embedded in a modern BoolProperty tag.
    fn flag(&self, key: &str) -> Result<bool, String> {
        let field = self.get(key).map_err(|e| format!("Boolean field: {e}"))?;
        if field.types.first().map(String::as_str) != Some("BoolProperty") {
            return Err(format!("Expected boolean {key}"));
        }
        Ok(field.flags & 16 != 0)
    }

    /// Resolve names and named enum variants through the package name map.
    fn name(&self, key: &str) -> Result<String, String> {
        let tag = self.get(key).map_err(|e| format!("Name field: {e}"))?;
        self.pkg
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Name {key}: {e}"))
    }

    /// Resolve an external package reference without loading the asset.
    fn import(&self, key: &str) -> Result<String, String> {
        let id = self.int(key).map_err(|e| format!("Reference field: {e}"))?;
        self.pkg
            .imported_package(id)
            .map_err(|e| format!("Import {key}: {e}"))?
            .map(str::to_owned)
            .ok_or_else(|| format!("Empty {key} reference"))
    }

    /// Decode the nested struct rows used by baked machines and transitions.
    fn rows(&self, key: &str, kind: &str) -> Result<Vec<Vec<FPropertyTag<'a>>>, String> {
        self.get(key)
            .map_err(|e| format!("Array field: {e}"))?
            .structures(&self.pkg.names, self.pkg.summary.ue5, kind)
            .map_err(|e| format!("Array {key}: {e}"))
    }

    /// Retrieve the direct property index used by FPoseLink.
    fn link(&self) -> Result<usize, String> {
        let tag = self
            .tags
            .iter()
            .find(|t| t.types.get(1).is_some_and(|s| s == "PoseLink"))
            .ok_or("Missing pose input")?;
        let fields = FPropertyTag::fields(
            &mut FArchive::new(tag.data),
            &self.pkg.names,
            self.pkg.summary.ue5,
        )
        .map_err(|e| format!("Pose link: {e}"))?;
        FFields {
            pkg: self.pkg,
            tags: &fields,
        }
        .index("LinkID")
        .map_err(|e| format!("Pose input: {e}"))
    }
}

pub struct FAnimAssetPlayer {
    pub package: String,
    pub rate: f64,
    pub start: f64,
    pub looping: bool,
    pub parameters: Option<[f64; 2]>,
}

pub enum FAnimGraphNode {
    Player(FAnimAssetPlayer),
    Machine {
        index: usize,
        max_transitions: usize,
        skip_first: bool,
    },
    Link {
        kind: String,
        input: usize,
    },
    Rule,
}

impl FAnimGraphNode {
    /// Decode the authored inputs on a class default object's reflected animation node.
    fn read(kind: &str, f: &FFields<'_, '_>) -> Result<Self, String> {
        match kind {
            "AnimNode_SequencePlayer" | "AnimNode_BlendSpacePlayer" => {
                let blend = kind == "AnimNode_BlendSpacePlayer";
                let rate = f
                    .real("PlayRate")
                    .map_err(|e| format!("Playback rate: {e}"))?;
                let basis = if blend {
                    1.
                } else {
                    f.real("PlayRateBasis")
                        .map_err(|e| format!("Playback basis: {e}"))?
                };
                let parameters = if blend {
                    Some([
                        f.real("X").map_err(|e| format!("Blend X: {e}"))?,
                        f.real("Y").map_err(|e| format!("Blend Y: {e}"))?,
                    ])
                } else {
                    None
                };
                Ok(Self::Player(FAnimAssetPlayer {
                    package: f
                        .import(if blend { "BlendSpace" } else { "Sequence" })
                        .map_err(|e| format!("Player asset: {e}"))?,
                    rate: if basis.abs() > 1e-8 { rate / basis } else { 0. },
                    start: f
                        .real("StartPosition")
                        .map_err(|e| format!("Start position: {e}"))?,
                    looping: f
                        .flag(if blend { "bLoop" } else { "bLoopAnimation" })
                        .map_err(|e| format!("Player loop: {e}"))?,
                    parameters,
                }))
            }
            "AnimNode_StateMachine" => Ok(Self::Machine {
                index: f
                    .index("StateMachineIndexInClass")
                    .map_err(|e| format!("Machine reference: {e}"))?,
                max_transitions: f
                    .index("MaxTransitionsPerFrame")
                    .map_err(|e| format!("Transition limit: {e}"))?,
                skip_first: f
                    .flag("bSkipFirstUpdateTransition")
                    .map_err(|e| format!("Initial transition: {e}"))?,
            }),
            "AnimNode_TransitionResult" => Ok(Self::Rule),
            "AnimNode_Root"
            | "AnimNode_StateResult"
            | "AnimNode_SaveCachedPose"
            | "AnimNode_UseCachedPose"
            | "AnimNode_Slot"
            | "AnimNode_ControlRig" => Ok(Self::Link {
                kind: kind.to_owned(),
                input: f.link().map_err(|e| format!("{kind} input: {e}"))?,
            }),
            _ => Err(format!("Unsupported animation node {kind}")),
        }
    }
}

pub struct UAnimBlueprintGeneratedClass {
    pub(crate) owner: i32,
    package: String,
    node_names: Vec<String>,
    controls: Vec<(usize, control_rig::FAnimNodeControlRig)>,
    pub name: String,
    pub skeleton: String,
    pub nodes: Vec<FAnimGraphNode>,
    pub machines: Vec<FBakedAnimationStateMachine>,
}

impl UAnimBlueprintGeneratedClass {
    /// Gather enabled control rig stages on the active output path in pose evaluation order.
    pub(crate) fn control_rigs(&self) -> Result<Vec<&control_rig::FAnimNodeControlRig>, String> {
        let mut link = self
            .nodes
            .iter()
            .position(|n| matches!(n,FAnimGraphNode::Link{kind,..} if kind=="AnimNode_Root"))
            .ok_or("Missing pose output")?;
        let mut stages = Vec::new();
        for _ in 0..self.nodes.len() {
            let Some(FAnimGraphNode::Link { input, .. }) = self.nodes.get(link) else {
                stages.reverse();
                return Ok(stages);
            };
            if let Some((_, rig)) = self.controls.iter().find(|(i, _)| *i == link) {
                stages.push(rig)
            }
            link = *input;
        }
        Err("Cyclic rig pose path".into())
    }

    /// Follow the root pose chain to its driving state machine before slot and rig processing.
    pub fn source_machine(&self) -> Result<usize, String> {
        let mut link = self
            .nodes
            .iter()
            .position(|node| matches!(node,FAnimGraphNode::Link{kind,..} if kind=="AnimNode_Root"))
            .ok_or("No graph root")?;
        for _ in 0..self.nodes.len() {
            match self.nodes.get(link) {
                Some(FAnimGraphNode::Machine { index, .. }) => return Ok(*index),
                Some(FAnimGraphNode::Link { input, .. }) => link = *input,
                _ => return Err(format!("No state machine at root source {link}")),
            }
        }
        Err("Cyclic animation root links".into())
    }

    /// Follow the blueprint's generated class and its default object instead of editor graph pins.
    pub fn read(bytes: &[u8], pkg: &FPackage) -> Result<Self, String> {
        let blueprint = pkg
            .exports
            .iter()
            .find(|e| e.asset && pkg.object(e.class) == Ok("AnimBlueprint"))
            .ok_or("Missing animation blueprint")?;
        let fields = FPropertyTag::read(bytes, pkg, blueprint)
            .map_err(|e| format!("Blueprint fields: {e}"))?;
        let source = FFields { pkg, tags: &fields };
        let id = source
            .int("GeneratedClass")
            .map_err(|e| format!("Generated class: {e}"))?;
        let class = usize::try_from(id)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| pkg.exports.get(i))
            .ok_or("Missing generated class export")?;
        if pkg
            .object(class.class)
            .map_err(|e| format!("Generated class type: {e}"))?
            != "AnimBlueprintGeneratedClass"
        {
            return Err(format!("Invalid animation class {}", class.name));
        }
        let tags = FPropertyTag::read(bytes, pkg, class)
            .map_err(|e| format!("Class {}: {e}", class.name))?;
        let generated = FFields { pkg, tags: &tags };
        let skeleton = generated
            .import("TargetSkeleton")
            .map_err(|e| format!("Generated skeleton: {e}"))?;
        let default_name = format!("Default__{}", class.name);
        let cdo = pkg
            .exports
            .iter()
            .find(|e| e.class == id && e.name == default_name)
            .ok_or("Missing animation default object")?;
        let defaults =
            FPropertyTag::read(bytes, pkg, cdo).map_err(|e| format!("Animation defaults: {e}"))?;
        let mut nodes = Vec::new();
        let mut node_names = Vec::new();
        let mut controls = Vec::new();
        for tag in defaults {
            let Some(kind) = tag.types.get(1).filter(|k| k.starts_with("AnimNode_")) else {
                continue;
            };
            let fields =
                FPropertyTag::fields(&mut FArchive::new(tag.data), &pkg.names, pkg.summary.ue5)
                    .map_err(|e| format!("Node {}: {e}", tag.name))?;
            if kind == "AnimNode_ControlRig"
                && let Some(rig) = control_rig::FAnimNodeControlRig::read(&fields, pkg)
                    .map_err(|e| format!("Node {}: {e}", tag.name))?
            {
                controls.push((nodes.len(), rig));
            }
            node_names.push(tag.name.clone());
            nodes.push(
                FAnimGraphNode::read(kind, &FFields { pkg, tags: &fields })
                    .map_err(|e| format!("Default {}: {e}", tag.name))?,
            );
        }
        let mut machines = Vec::new();
        for row in generated
            .rows("BakedStateMachines", "BakedAnimationStateMachine")
            .map_err(|e| format!("Machine table: {e}"))?
        {
            machines.push(
                FBakedAnimationStateMachine::read(&FFields { pkg, tags: &row }, &nodes)
                    .map_err(|e| format!("Machine {}: {e}", machines.len()))?,
            );
        }
        for node in &nodes {
            match node {
                FAnimGraphNode::Link { input, .. } if *input >= nodes.len() => {
                    return Err(format!("Invalid pose input {input}"));
                }
                FAnimGraphNode::Machine { index, .. } if *index >= machines.len() => {
                    return Err(format!("Invalid state machine {index}"));
                }
                _ => {}
            }
        }
        Ok(Self {
            name: blueprint.name.clone(),
            node_names,
            controls,
            owner: id,
            package: pkg.summary.name.clone(),
            skeleton,
            nodes,
            machines,
        })
    }

    /// Follow the source chain to an asset player or nested machine for state preview.
    pub fn state_source(&self, machine: usize, state: usize) -> Result<usize, String> {
        let entry = self
            .machines
            .get(machine)
            .and_then(|m| m.states.get(state))
            .ok_or_else(|| format!("Unknown state {machine}/{state}"))?;
        let mut index = entry.root;
        for _ in 0..self.nodes.len() {
            match self.nodes.get(index) {
                Some(FAnimGraphNode::Link { input, kind })
                    if matches!(
                        kind.as_str(),
                        "AnimNode_StateResult"
                            | "AnimNode_SaveCachedPose"
                            | "AnimNode_UseCachedPose"
                    ) =>
                {
                    index = *input
                }
                Some(FAnimGraphNode::Player(_) | FAnimGraphNode::Machine { .. }) => {
                    return Ok(index);
                }
                _ => return Err(format!("Unsupported state input {index}")),
            }
        }
        Err(format!("Cyclic pose reference in {}", entry.name))
    }
}
