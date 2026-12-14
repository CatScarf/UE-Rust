#[path = "../RigVMFunctions/Simulation/RigVMFunction_AlphaInterp.rs"]
pub mod alpha;
#[path = "RigVMByteCode.rs"]
mod bytecode;
#[path = "RigVMExecuteContext.rs"]
mod context;
#[path = "RigVMDispatchFactory.rs"]
mod dispatch;
#[path = "RigVMMemoryHandle.rs"]
mod handle;
#[path = "RigVMMemoryStorageStruct.rs"]
mod memory;
pub use bytecode::FRigVMOperand;
pub use bytecode::{ERigVMMemoryType, EUnary, FRigVMBranchInfo, FRigVMByteCode, FRigVMInstruction};
pub use context::{FRigVMExecuteContext, FRigVMHost};
pub use dispatch::{FRigVMDispatch, FRigVMUnitRegistry};
pub use handle::{FRigVMMemory, FRigVMValue};
pub use memory::{FRigVMMemoryStorageStruct, FRigVMPropertyPathDescription, FRigVMRegister};

use core_uobject::package::FPackage;
use ue_core::archive::FArchive;

type Result<T> = std::result::Result<T, String>;
const RIG_VERSION: [u32; 4] = [0xdc49959b, 0x53c04de7, 0x9156ea88, 0x5e7c5d39];
const BAG_VERSION: [u32; 4] = [0x134a157e, 0xd5e249a3, 0x8d4e843c, 0x98fe9e31];

struct Reader<'a, 'p> {
    package: &'p FPackage,
    ar: FArchive<'a>,
    version: i32,
}

impl Reader<'_, '_> {
    /// Read a single instruction or layout discriminator.
    fn byte(&mut self) -> Result<u8> {
        let data = self
            .ar
            .take(1)
            .map_err(|e| format!("Byte at {}: {e}", self.ar.position))?;
        Ok(data[0])
    }

    /// Read an unaligned bytecode handle in package byte order.
    fn word(&mut self) -> Result<u16> {
        let data = self
            .ar
            .take(2)
            .map_err(|e| format!("Word at {}: {e}", self.ar.position))?;
        Ok(u16::from_le_bytes([data[0], data[1]]))
    }

    /// Reject counts larger than the instruction and operand address space.
    fn count(&mut self, label: &str) -> Result<usize> {
        let n = self
            .ar
            .count(label)
            .map_err(|e| format!("RigVM {label}: {e}"))?;
        if n > usize::from(u16::MAX) {
            return Err(format!("Too many {label}: {n}"));
        }
        Ok(n)
    }

    /// Resolve a numbered FName through the containing package.
    fn name(&mut self) -> Result<String> {
        self.package
            .names
            .resolve(&mut self.ar)
            .map_err(|e| format!("RigVM name: {e}"))
    }
}

pub struct URigVM<'a> {
    pub hash: u32,
    pub functions: Vec<String>,
    pub code: FRigVMByteCode,
    pub public_context: [String; 2],
    pub external_paths: Vec<FRigVMPropertyPathDescription>,
    pub literal: FRigVMMemoryStorageStruct<'a>,
    pub work: FRigVMMemoryStorageStruct<'a>,
    pub debug: FRigVMMemoryStorageStruct<'a>,
}

impl<'a> URigVM<'a> {
    /// Locate a single native VM export without interpreting it as tagged UObject data.
    pub fn load(bytes: &'a [u8], package: &FPackage) -> Result<Self> {
        let mut vm = None;
        for export in &package.exports {
            if package
                .object(export.class)
                .map_err(|e| format!("Export {}: {e}", export.name))?
                == "RigVM"
            {
                if vm.is_some() {
                    return Err("Multiple native rig VMs in package".into());
                }
                let begin =
                    usize::try_from(export.offset).map_err(|e| format!("VM offset: {e}"))?;
                let size = usize::try_from(export.size).map_err(|e| format!("VM size: {e}"))?;
                let end = begin.checked_add(size).ok_or("VM export overflow")?;
                vm = Some(bytes.get(begin..end).ok_or("VM outside package")?);
            }
        }
        Self::read(vm.ok_or("No RigVM export")?, package)
            .map_err(|e| format!("RigVM {}: {e}", package.summary.name))
    }

    /// Deserialize the deterministic VM program and property-bag memory images.
    fn read(data: &'a [u8], package: &FPackage) -> Result<Self> {
        let version = package
            .summary
            .custom_version(RIG_VERSION)
            .ok_or("Missing RigVM version")?;
        let bag = package.summary.custom_version(BAG_VERSION);
        if !(17..=18).contains(&version) || bag != Some(3) {
            return Err(format!(
                "Unsupported VM version {version} or property bag {bag:?}"
            ));
        }
        let mut r = Reader {
            package,
            ar: FArchive::new(data),
            version,
        };
        let hash =
            r.ar.i32("VM hash")
                .map_err(|e| format!("Read VM hash: {e}"))? as u32;
        let external_paths = FRigVMPropertyPathDescription::read(&mut r)
            .map_err(|e| format!("External paths: {e}"))?;
        let functions = (0..r.count("functions")?)
            .map(|i| r.name().map_err(|e| format!("Function {i}: {e}")))
            .collect::<Result<_>>()?;
        let code = FRigVMByteCode::read(&mut r).map_err(|e| format!("Read program: {e}"))?;
        let public_context = [r.name()?, r.name()?];
        if r.count("parameters")? != 0 || r.count("legacy debug mappings")? != 0 {
            return Err("Unsupported legacy parameters or debug remap".into());
        }
        let literal = FRigVMMemoryStorageStruct::read(&mut r, 1)
            .map_err(|e| format!("Literal memory: {e}"))?;
        let work =
            FRigVMMemoryStorageStruct::read(&mut r, 0).map_err(|e| format!("Work memory: {e}"))?;
        let debug =
            FRigVMMemoryStorageStruct::read(&mut r, 3).map_err(|e| format!("Debug memory: {e}"))?;
        if r.ar.position != data.len() {
            return Err(format!(
                "Unparsed VM data at {} of {}",
                r.ar.position,
                data.len()
            ));
        }
        let vm = Self {
            hash,
            functions,
            code,
            public_context,
            external_paths,
            literal,
            work,
            debug,
        };
        vm.validate().map_err(|e| format!("Invalid program: {e}"))?;
        Ok(vm)
    }

    /// Verify callable, jump and register references before handing a graph to a host.
    fn validate(&self) -> Result<()> {
        use FRigVMInstruction as Op;
        let code = &self.code;
        for (pc, op) in code.instructions.iter().enumerate() {
            match op {
                Op::Execute { function, .. } if *function >= self.functions.len() => {
                    return Err(format!("Unbound function {function} at {pc}"));
                }
                Op::Jump { target, .. } if *target >= code.instructions.len() => {
                    return Err(format!("Invalid jump {pc} -> {target}"));
                }
                Op::Branch { first, .. }
                    if code.branches.get(*first).is_none_or(|b| b.owner != pc) =>
                {
                    return Err(format!("Missing branch {first} at {pc}"));
                }
                _ => {}
            }
        }
        for arg in code.operands() {
            let bank = match arg.memory {
                ERigVMMemoryType::Work => Some(&self.work),
                ERigVMMemoryType::Literal => Some(&self.literal),
                ERigVMMemoryType::External => None,
                ERigVMMemoryType::Debug => Some(&self.debug),
            };
            if bank.is_some_and(|b| usize::from(arg.index) >= b.registers.len()) {
                return Err(format!("Unknown register {arg:?}"));
            }
            let paths = bank.map_or(&self.external_paths, |b| &b.paths);
            if arg.path.is_some_and(|p| usize::from(p) >= paths.len()) {
                return Err(format!("Unknown path {arg:?}"));
            }
        }
        Ok(())
    }

    /// Format the live instruction stream and its native dispatch names for UBT inspection.
    pub fn disassemble(&self) -> String {
        let mut rows = vec![format!(
            "RigVM {:08x} {:?} functions={} instructions={} branches={} literal={} work={} entries={:?}",
            self.hash,
            self.public_context,
            self.functions.len(),
            self.code.instructions.len(),
            self.code.branches.len(),
            self.literal.registers.len(),
            self.work.registers.len(),
            self.code.entries
        )];
        for (pc, op) in self.code.instructions.iter().enumerate() {
            let text = match op {
                FRigVMInstruction::Execute { function, args } => {
                    format!("{} {args:?}", self.functions[*function])
                }
                _ => format!("{op:?}"),
            };
            rows.push(format!("{pc:04} {text}"))
        }
        rows.join("\n")
    }
}
