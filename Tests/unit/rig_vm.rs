#[path = "rig_vm_core_types.rs"]
mod rig_vm_core_types;
#[path = "rig_vm_dispatches_and_strings.rs"]
mod rig_vm_dispatches_and_strings;
#[path = "rig_vm_draw_trace_debug.rs"]
mod rig_vm_draw_trace_debug;
#[path = "rig_vm_exec_anim_sim.rs"]
mod rig_vm_exec_anim_sim;
#[path = "rig_vm_host_and_assets.rs"]
mod rig_vm_host_and_assets;
#[path = "rig_vm_memory_and_debug.rs"]
mod rig_vm_memory_and_debug;
#[path = "rig_vm_registry_and_templates.rs"]
mod rig_vm_registry_and_templates;
#[path = "rig_vm_type_and_property_utils.rs"]
mod rig_vm_type_and_property_utils;
#[path = "rig_vm_ue6_math_parity.rs"]
mod rig_vm_ue6_math_parity;

use rig_vm::{EUnary, FRigVMInstruction as Op, FRigVMOperand as Arg};

struct Counter([i32; 4]);
impl rig_vm::FRigVMHost for Counter {
    /// Assign a boolean or apply an integer update to a test register.
    fn unary(&mut self, op: EUnary, address: Arg) -> Result<(), String> {
        let value = &mut self.0[usize::from(address.index)];
        *value = match op {
            EUnary::Zero => 0,
            EUnary::Bool(b) => i32::from(b),
            EUnary::Increment => *value + 1,
            EUnary::Decrement => *value - 1,
        };
        Ok(())
    }
    /// Copy a scalar test register.
    fn copy(&mut self, from: Arg, to: Arg) -> Result<(), String> {
        self.0[usize::from(to.index)] = self.0[usize::from(from.index)];
        Ok(())
    }
    /// Compare the current counter to the supplied bound.
    fn equal(&self, a: Arg, b: Arg) -> Result<bool, String> {
        Ok(self.0[usize::from(a.index)] == self.0[usize::from(b.index)])
    }
    /// Read a branch predicate.
    fn condition(&self, arg: Arg) -> Result<bool, String> {
        Ok(self.0[usize::from(arg.index)] != 0)
    }
    /// Map the predicate to a named control flow output.
    fn label(&self, arg: Arg) -> Result<&str, String> {
        Ok(
            if self
                .condition(arg)
                .map_err(|e| format!("Read predicate: {e}"))?
            {
                "True"
            } else {
                "False"
            },
        )
    }
    /// Invoke the counter unit in the test graph.
    fn execute(&mut self, f: usize, args: &[Arg]) -> Result<(), String> {
        match (f, args) {
            (0, [arg]) => self.unary(EUnary::Increment, *arg),
            _ => Err("Unknown counter unit".into()),
        }
    }
}

/// Execute a bounded loop and a named branch through a host unit.
pub fn run() -> Result<(), String> {
    let [a, b, c, d] = [0, 1, 2, 3].map(|index| Arg {
        memory: rig_vm::ERigVMMemoryType::Work,
        index,
        path: None,
    });
    let code = rig_vm::FRigVMByteCode {
        entries: [("Tick".into(), 0)].into(),
        branches: vec![rig_vm::FRigVMBranchInfo {
            label: "True".into(),
            owner: 4,
            argument: -1,
            first: 6,
            end: 7,
        }],
        instructions: vec![
            Op::Unary(EUnary::Zero, a),
            Op::Execute {
                function: 0,
                args: vec![a],
            },
            Op::Compare {
                left: a,
                right: b,
                result: c,
                equal: true,
            },
            Op::Jump {
                target: 1,
                condition: Some((c, false)),
            },
            Op::Branch { label: c, first: 0 },
            Op::Exit,
            Op::Copy {
                source: a,
                target: d,
                register_type: 0,
            },
            Op::Exit,
        ],
    };
    let mut host = Counter([0, 3, 0, 0]);
    let mut context = rig_vm::FRigVMExecuteContext::new(&code, &mut host);
    assert!(context.run("Tick", 5).is_err());
    assert_eq!(
        context.run("Tick", 32).map_err(|e| format!("Loop: {e}"))?,
        13
    );
    assert_eq!(host.0, [3, 3, 1, 3]);
    rig_vm_core_types::run()?;
    rig_vm_type_and_property_utils::run()?;
    rig_vm_registry_and_templates::run()?;
    rig_vm_memory_and_debug::run()?;
    rig_vm_host_and_assets::run()?;
    rig_vm_draw_trace_debug::run()?;
    rig_vm_dispatches_and_strings::run()?;
    rig_vm_exec_anim_sim::run()?;
    rig_vm_ue6_math_parity::run()?;
    Ok(())
}
