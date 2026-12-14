use super::{
    ERigVMMemoryType as Bank, FRigVMMemoryStorageStruct as Storage, FRigVMOperand as Arg, Result,
    URigVM,
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

#[derive(Clone, Debug, PartialEq)]
pub enum FRigVMValue {
    Bool(bool),
    Int(i32),
    UInt(u32),
    Float(f32),
    Double(f64),
    Name(String),
    Struct(BTreeMap<String, Self>),
    Array(Vec<Self>),
}

impl FRigVMValue {
    /// Decode reflected members while bounding the depth of nested rig properties.
    fn record(tags: &[FPropertyTag<'_>], package: &FPackage, depth: usize) -> Result<Self> {
        let mut fields = BTreeMap::new();
        for field in tags {
            let value = Self::decode(field, package, depth)
                .map_err(|e| format!("Member {}: {e}", field.name))?;
            if fields.insert(field.name.clone(), value).is_some() {
                return Err(format!("Duplicate member {}", field.name));
            }
        }
        Ok(Self::Struct(fields))
    }

    /// Convert a packed vector or quaternion to the named fields used by reflected copy paths.
    pub fn coordinates<const N: usize>(values: [f64; N]) -> Self {
        Self::Struct(
            ["X", "Y", "Z", "W"]
                .into_iter()
                .zip(values)
                .map(|(name, x)| (name.to_owned(), Self::Double(x)))
                .collect(),
        )
    }

    /// Decode native tagged values without instantiating editor-only reflection objects.
    fn decode(field: &FPropertyTag<'_>, pkg: &FPackage, depth: usize) -> Result<Self> {
        if depth >= 32 {
            return Err("Rig property nesting limit".into());
        }
        let mut ar = FArchive::new(field.data);
        let ty = |i: usize| field.types.get(i).map(String::as_str);
        let value = match (ty(0), ty(1)) {
            (Some("BoolProperty"), _) => Self::Bool(field.flags & 16 != 0),
            (Some("IntProperty"), _) => {
                Self::Int(ar.i32("integer").map_err(|e| format!("Integer: {e}"))?)
            }
            (Some("UInt32Property"), _) => {
                Self::UInt(ar.i32("unsigned").map_err(|e| format!("UInt: {e}"))? as u32)
            }
            (Some("UInt16Property"), _) => {
                let bytes = ar.take(2).map_err(|e| format!("Short: {e}"))?;
                Self::UInt(u32::from(u16::from_le_bytes([bytes[0], bytes[1]])))
            }
            (Some("FloatProperty"), _) => Self::Float(f32::from_bits(
                ar.i32("float").map_err(|e| format!("Float: {e}"))? as u32,
            )),
            (Some("DoubleProperty"), _) => {
                Self::Double(ar.doubles::<1>().map_err(|e| format!("Double: {e}"))?[0])
            }
            (Some("NameProperty" | "EnumProperty"), _) => Self::Name(
                pkg.names
                    .resolve(&mut ar)
                    .map_err(|e| format!("Name: {e}"))?,
            ),
            (Some("StructProperty"), Some("Vector")) => {
                Self::coordinates(ar.doubles::<3>().map_err(|e| format!("Vector: {e}"))?)
            }
            (Some("StructProperty"), Some("Quat")) => {
                Self::coordinates(ar.doubles::<4>().map_err(|e| format!("Quaternion: {e}"))?)
            }
            (Some("StructProperty"), _) => {
                let fields = FPropertyTag::fields(&mut ar, &pkg.names, pkg.summary.ue5)
                    .map_err(|e| format!("Struct: {e}"))?;
                Self::record(&fields, pkg, depth + 1).map_err(|e| format!("Nested value: {e}"))?
            }
            (Some("ArrayProperty"), Some("StructProperty")) => {
                let kind = ty(2).ok_or("Missing array type")?;
                let rows = field
                    .structures(&pkg.names, pkg.summary.ue5, kind)
                    .map_err(|e| format!("Array {kind}: {e}"))?;
                return rows
                    .iter()
                    .enumerate()
                    .map(|(n, row)| {
                        Self::record(row, pkg, depth + 1).map_err(|e| format!("{kind}[{n}]: {e}"))
                    })
                    .collect::<Result<_>>()
                    .map(Self::Array);
            }
            (Some("ArrayProperty"), kind) => {
                let count = ar.count("array count").map_err(|e| format!("Array: {e}"))?;
                let mut array = Vec::new();
                for n in 0..count {
                    match kind {
                        Some("NameProperty") => array.push(Self::Name(
                            pkg.names
                                .resolve(&mut ar)
                                .map_err(|e| format!("Name {n}: {e}"))?,
                        )),
                        Some("IntProperty") => array.push(Self::Int(
                            ar.i32("element").map_err(|e| format!("Int {n}: {e}"))?,
                        )),
                        _ => return Err(format!("Unsupported array {kind:?}")),
                    }
                }
                Self::Array(array)
            }
            kind => return Err(format!("Unknown rig value {kind:?}")),
        };
        if ar.position != field.data.len() {
            return Err(format!("Unexpected payload size for {}", field.name));
        }
        Ok(value)
    }

    /// Follow a reflected field or a decimal element index.
    pub fn member(&self, name: &str) -> Result<&Self> {
        match self {
            Self::Struct(fields) => fields.get(name),
            Self::Array(items) => items.get(
                name.parse::<usize>()
                    .map_err(|e| format!("Index {name}: {e}"))?,
            ),
            _ => None,
        }
        .ok_or_else(|| format!("Missing member {name}"))
    }

    /// Follow a mutable subfield without creating absent members.
    pub fn member_mut(&mut self, name: &str) -> Result<&mut Self> {
        match self {
            Self::Struct(fields) => fields.get_mut(name),
            Self::Array(items) => items.get_mut(
                name.parse::<usize>()
                    .map_err(|e| format!("Index {name}: {e}"))?,
            ),
            _ => None,
        }
        .ok_or_else(|| format!("Missing mutable member {name}"))
    }

    /// Convert between native floating-point property widths on assignment.
    fn assign(&mut self, value: Self) -> Result<()> {
        match (self, value) {
            (Self::Float(x), Self::Double(y)) => *x = y as f32,
            (Self::Double(x), Self::Float(y)) => *x = f64::from(y),
            (dst, value) if std::mem::discriminant(dst) == std::mem::discriminant(&value) => {
                *dst = value
            }
            _ => return Err("Incompatible RigVM assignment".into()),
        }
        Ok(())
    }
}

pub struct FRigVMMemory {
    pub external: Vec<FRigVMValue>,
    literal: Vec<FRigVMValue>,
    work: Vec<FRigVMValue>,
    paths: [Vec<String>; 4],
}

impl FRigVMMemory {
    /// Build instance-local writable registers from the VM's serialized defaults.
    pub fn new(vm: &URigVM<'_>, pkg: &FPackage, external: Vec<FRigVMValue>) -> Result<Self> {
        let decode = |bank: &Storage<'_>| {
            bank.registers
                .iter()
                .map(|r| {
                    let value = r
                        .value
                        .as_ref()
                        .ok_or_else(|| format!("No value for {}", r.name))?;
                    FRigVMValue::decode(value, pkg, 0)
                        .map_err(|e| format!("Default {}: {e}", r.name))
                })
                .collect::<Result<Vec<_>>>()
        };
        Ok(Self {
            external,
            paths: [
                &vm.work.paths,
                &vm.literal.paths,
                &vm.external_paths,
                &vm.debug.paths,
            ]
            .map(|bank| bank.iter().map(|p| p.segment.clone()).collect()),
            literal: decode(&vm.literal).map_err(|e| format!("Literals: {e}"))?,
            work: decode(&vm.work).map_err(|e| format!("Work: {e}"))?,
        })
    }

    /// Select the path table belonging to the operand's own memory bank.
    fn path(paths: &[Vec<String>; 4], arg: Arg) -> Result<Option<&str>> {
        let Some(index) = arg.path else {
            return Ok(None);
        };
        let paths = match arg.memory {
            Bank::Work => &paths[0],
            Bank::Literal => &paths[1],
            Bank::External => &paths[2],
            Bank::Debug => &paths[3],
        };
        paths
            .get(usize::from(index))
            .map(|p| Some(p.as_str()))
            .ok_or_else(|| format!("Missing path {arg:?}"))
    }

    /// Read a whole register or one of its reflected subfields.
    pub fn get(&self, arg: Arg) -> Result<&FRigVMValue> {
        let bank = match arg.memory {
            Bank::Work => &self.work,
            Bank::External => &self.external,
            Bank::Literal => &self.literal,
            Bank::Debug => return Err("Debug memory cannot feed execution".into()),
        };
        let mut value = bank
            .get(usize::from(arg.index))
            .ok_or_else(|| format!("Missing {arg:?}"))?;
        if let Some(path) = Self::path(&self.paths, arg).map_err(|e| format!("Read path: {e}"))? {
            for field in path.split('.') {
                value = value
                    .member(field)
                    .map_err(|e| format!("Read {path}: {e}"))?
            }
        }
        Ok(value)
    }

    /// Write only mutable work or host-owned external storage.
    pub fn set(&mut self, arg: Arg, value: FRigVMValue) -> Result<()> {
        let path = Self::path(&self.paths, arg).map_err(|e| format!("Write path: {e}"))?;
        let bank = match arg.memory {
            Bank::Work => &mut self.work,
            Bank::External => &mut self.external,
            _ => return Err(format!("Read-only {arg:?}")),
        };
        let mut out = bank
            .get_mut(usize::from(arg.index))
            .ok_or_else(|| format!("Missing target {arg:?}"))?;
        if let Some(path) = path {
            for field in path.split('.') {
                out = out
                    .member_mut(field)
                    .map_err(|e| format!("Write {path}: {e}"))?
            }
        }
        out.assign(value)
            .map_err(|e| format!("Assign {arg:?}: {e}"))
    }
}
