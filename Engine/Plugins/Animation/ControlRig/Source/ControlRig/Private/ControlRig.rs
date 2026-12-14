#[path = "Units/Collision/RigUnit_WorldCollision.rs"]
mod collision;
#[path = "Units/Highlevel/Hierarchy/RigUnit_ModifyTransforms.rs"]
mod hierarchy;
#[path = "AnimNode_ControlRig.rs"]
mod node;

pub use collision::IRigWorld;
pub use node::FAnimNodeControlRig;
use rig_vm::{FRigVMMemory as Memory, FRigVMOperand as Arg, FRigVMUnitRegistry, FRigVMValue as V};
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

pub struct UControlRig {
    code: rig_vm::FRigVMByteCode,
    functions: Vec<String>,
    memory: Memory,
    variables: BTreeMap<String, usize>,
    smoothing: std::collections::HashMap<Arg, f32>,
    indices: BTreeMap<String, usize>,
    parents: Vec<Option<usize>>,
    pub diagnostics: FControlRigStats,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct FControlRigStats {
    pub instructions: usize,
    pub traces: usize,
    pub hits: usize,
    pub solves: usize,
    pub adjustments: usize,
}

struct FControlRigExecuteContext<'a> {
    pose: &'a mut [FTransform],
    parents: &'a [Option<usize>],
    indices: &'a BTreeMap<String, usize>,
    smoothing: &'a mut std::collections::HashMap<Arg, f32>,
    world: &'a dyn IRigWorld,
    component: FTransform,
    delta: f32,
    stats: &'a mut FControlRigStats,
}

impl UControlRig {
    /// Transfer the current component pose and execute the public forward solve event.
    pub fn evaluate(
        &mut self,
        pose: &mut [FTransform],
        component: FTransform,
        world: &dyn IRigWorld,
        delta: f32,
    ) -> Result<(), String> {
        if pose.len() != self.parents.len() || !delta.is_finite() || delta < 0. {
            return Err("Invalid control rig pose or time step".into());
        }
        self.diagnostics = FControlRigStats::default();
        let mut context = FControlRigExecuteContext {
            pose,
            parents: &self.parents,
            indices: &self.indices,
            smoothing: &mut self.smoothing,
            world,
            component,
            delta,
            stats: &mut self.diagnostics,
        };
        let mut host = rig_vm::FRigVMDispatch {
            memory: &mut self.memory,
            functions: &self.functions,
            units: &mut context,
        };
        let mut interpreter = rig_vm::FRigVMExecuteContext::new(&self.code, &mut host);
        self.diagnostics.instructions = interpreter
            .run(
                "Forwards Solve",
                self.code.instructions.len().saturating_mul(64),
            )
            .map_err(|e| format!("Control rig evaluation: {e}"))?;
        Ok(())
    }

    /// Copy an exposed Boolean into the rig variable selected by the animation graph.
    pub fn set_bool(&mut self, name: &str, value: bool) -> Result<(), String> {
        let index = *self
            .variables
            .get(name)
            .ok_or_else(|| format!("Unknown external {name}"))?;
        let V::Bool(target) = &mut self.memory.external[index] else {
            return Err(format!("Nonboolean external {name}"));
        };
        *target = value;
        Ok(())
    }
}

impl FRigVMUnitRegistry for FControlRigExecuteContext<'_> {
    /// Route native rig dispatches to the active pose, simulation state and collision scene.
    fn dispatch(&mut self, name: &str, args: &[Arg], memory: &mut Memory) -> Result<(), String> {
        match name {
            "FRigUnit_BeginExecution::Execute" | "FRigUnit_SequenceExecution::Execute"
                if args.is_empty() =>
            {
                Ok(())
            }
            "FRigUnit_GetTransform::Execute" => self.get_transform(memory, args),
            "FRigUnit_SphereTraceByTraceChannel::Execute" => self.sweep(memory, args),
            "FRigVMFunction_AlphaInterp::Execute" => {
                rig_vm::alpha::apply(memory, args, self.delta, self.smoothing)
            }
            "FRigUnit_ModifyTransforms::Execute" => self.modify(memory, args),
            "FRigUnit_PBIK::Execute" => {
                let indices = self.indices;
                pbik::FRigUnitPBIK::execute(memory, args, self.pose, self.parents, |name| {
                    indices
                        .get(&name.to_ascii_lowercase())
                        .copied()
                        .ok_or_else(|| format!("Unknown solver bone {name}"))
                })
                .map_err(|e| format!("Solve PBIK: {e}"))?;
                self.stats.solves += 1;
                Ok(())
            }
            _ => Err(format!("Unregistered control rig function {name}")),
        }
    }
}
