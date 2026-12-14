use super::{Reader, Result};
use core_uobject::property::FPropertyTag;
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FRigVMPropertyPathDescription {
    pub register: usize,
    pub head: String,
    pub segment: String,
}

#[derive(Debug)]
pub struct FRigVMRegister<'a> {
    pub name: String,
    pub kind: u8,
    pub containers: Vec<u8>,
    pub type_name: String,
    pub value: Option<FPropertyTag<'a>>,
}

#[derive(Debug, Default)]
pub struct FRigVMMemoryStorageStruct<'a> {
    pub registers: Vec<FRigVMRegister<'a>>,
    pub paths: Vec<FRigVMPropertyPathDescription>,
}

impl FRigVMPropertyPathDescription {
    /// Keep the original reflected head type because offsets may be reused by different registers.
    pub(super) fn read(r: &mut Reader<'_, '_>) -> Result<Vec<Self>> {
        let mut paths = Vec::new();
        for i in 0..r.count("property paths")? {
            let register =
                r.ar.count("path property")
                    .map_err(|e| format!("Path {i}: {e}"))?;
            let head = r.ar.string().map_err(|e| format!("Path {i} head: {e}"))?;
            let segment =
                r.ar.string()
                    .map_err(|e| format!("Path {i} segment: {e}"))?;
            paths.push(Self {
                register,
                head,
                segment,
            })
        }
        Ok(paths)
    }
}

impl<'a> FRigVMRegister<'a> {
    /// Read a native property bag descriptor without guessing its layout from the property name.
    fn read(r: &mut Reader<'a, '_>) -> Result<Self> {
        let object =
            r.ar.i32("register type")
                .map_err(|e| format!("Register class: {e}"))?;
        let type_name = if object == 0 {
            String::new()
        } else {
            r.package
                .object(object)
                .map_err(|e| format!("Register type {object}: {e}"))?
                .to_owned()
        };
        r.ar.guid()
            .map_err(|e| format!("Register identifier: {e}"))?;
        let name = r.name()?;
        let kind = r.byte()?;
        let depth = r.byte()?;
        let containers =
            r.ar.take(usize::from(depth))
                .map_err(|e| format!("Containers for {name}: {e}"))?
                .to_vec();
        if r.ar
            .boolean()
            .map_err(|e| format!("Metadata marker: {e}"))?
        {
            return Err(format!("Metadata on register {name} is unsupported"));
        }
        Ok(Self {
            name,
            kind,
            containers,
            type_name,
            value: None,
        })
    }
}

impl<'a> FRigVMMemoryStorageStruct<'a> {
    /// Bind serialized defaults by descriptor name while keeping unknown structs borrowed from the package.
    pub(super) fn read(r: &mut Reader<'a, '_>, expected: u8) -> Result<Self> {
        let mut registers = Vec::new();
        if r.ar
            .boolean()
            .map_err(|e| format!("Property bag presence: {e}"))?
        {
            let mut lookup = std::collections::HashMap::new();
            for n in 0..r.count("register descriptors")? {
                let item = FRigVMRegister::read(r).map_err(|e| format!("Descriptor {n}: {e}"))?;
                if lookup.insert(item.name.clone(), n).is_some() {
                    return Err(format!("Duplicate register {}", item.name));
                }
                registers.push(item);
            }
            let size =
                r.ar.count("bag bytes")
                    .map_err(|e| format!("Register payload: {e}"))?;
            let mut block = FArchive::new(
                r.ar.take(size)
                    .map_err(|e| format!("Bag of {size} bytes: {e}"))?,
            );
            let tags = FPropertyTag::fields(&mut block, &r.package.names, r.package.summary.ue5)
                .map_err(|e| format!("Property bag tags: {e}"))?;
            if block.position != size {
                return Err(format!("Read {} of {size} bag bytes", block.position));
            }
            for tag in tags {
                let id = *lookup
                    .get(&tag.name)
                    .ok_or_else(|| format!("Undeclared register {}", tag.name))?;
                if registers[id].value.replace(tag).is_some() {
                    return Err(format!("Duplicate default at {id}"));
                }
            }
        }
        let kind = r.byte()?;
        if kind != expected {
            return Err(format!("Memory bank {kind}, expected {expected}"));
        }
        let paths =
            FRigVMPropertyPathDescription::read(r).map_err(|e| format!("Property paths: {e}"))?;
        Ok(Self { registers, paths })
    }
}
