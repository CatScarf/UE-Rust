use super::{
    package::FPackage,
    resource::{FNameMap, FObjectExport},
};
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FPropertyTag<'a> {
    pub name: String,
    pub types: Vec<String>,
    pub index: usize,
    pub flags: u8,
    pub data: &'a [u8],
}

impl<'a> FPropertyTag<'a> {
    /// Read the preorder type nodes using the serialized parameter counts.
    fn type_name(ar: &mut FArchive<'_>, names: &FNameMap) -> Result<Vec<String>, String> {
        let mut nodes = Vec::new();
        let mut remaining = 1usize;
        while remaining != 0 {
            let name = names
                .resolve(ar)
                .map_err(|e| format!("Property type name failed: {e}"))?;
            let children = ar
                .count("inner count")
                .map_err(|e| format!("Invalid type node {name}: {e}"))?;
            remaining = remaining - 1 + children;
            nodes.push(name);
        }
        Ok(nodes)
    }

    /// Read the optional tag fields in their on-disk order.
    fn attributes(ar: &mut FArchive<'_>) -> Result<(u8, usize), String> {
        let flags = ar.take(1).map_err(|e| format!("Missing tag flags: {e}"))?[0];
        if flags & !0x3f != 0 {
            return Err(format!("Unknown property flags {flags:#x}"));
        }
        let index = if flags & 1 != 0 {
            ar.count("property index")
                .map_err(|e| format!("Property index failed: {e}"))?
        } else {
            0
        };
        if flags & 2 != 0 {
            ar.guid()
                .map_err(|e| format!("Property GUID failed: {e}"))?;
        }
        if flags & 4 != 0 {
            let ext = ar.take(1).map_err(|e| format!("Missing extension: {e}"))?[0];
            if ext & !6 != 0 {
                return Err(format!("Unknown tag extension {ext:#x}"));
            }
            if ext & 2 != 0 {
                ar.take(5)
                    .map_err(|e| format!("Override data failed: {e}"))?;
            }
            if ext & 4 != 0 {
                ar.boolean()
                    .map_err(|e| format!("External flag failed: {e}"))?;
            }
        }
        Ok((flags, index))
    }

    /// Read a legacy property header including optional array and struct type metadata.
    pub fn legacy(
        ar: &mut FArchive<'_>,
        names: &FNameMap,
    ) -> Result<Option<(Self, usize)>, String> {
        let name = names
            .resolve(ar)
            .map_err(|e| format!("Legacy name failed: {e}"))?;
        if name == "None" {
            return Ok(None);
        }
        let mut types = vec![
            names
                .resolve(ar)
                .map_err(|e| format!("{name} type failed: {e}"))?,
        ];
        let size = ar
            .count("size")
            .map_err(|e| format!("{name} size failed: {e}"))?;
        let index = ar
            .count("index")
            .map_err(|e| format!("{name} index failed: {e}"))?;
        let mut flags = 0;
        match types[0].as_str() {
            "StructProperty" => {
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Struct type failed: {e}"))?,
                );
                ar.guid().map_err(|e| format!("Struct ID failed: {e}"))?;
            }
            "BoolProperty" => {
                if ar.take(1).map_err(|e| format!("Boolean failed: {e}"))?[0] != 0 {
                    flags |= 16;
                }
            }
            "MapProperty" => {
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Key type failed: {e}"))?,
                );
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Value type failed: {e}"))?,
                );
            }
            "ArrayProperty" | "SetProperty" | "ByteProperty" | "EnumProperty"
            | "OptionalProperty" => {
                types.push(
                    names
                        .resolve(ar)
                        .map_err(|e| format!("Inner type failed: {e}"))?,
                );
            }
            _ => {}
        }
        if ar
            .take(1)
            .map_err(|e| format!("Missing property GUID flag: {e}"))?[0]
            != 0
        {
            ar.guid()
                .map_err(|e| format!("Missing property GUID: {e}"))?;
        }
        Ok(Some((
            Self {
                name,
                types,
                index,
                flags,
                data: &[],
            },
            size,
        )))
    }

    /// Read a terminated tagged struct while retaining slices of unknown native payloads.
    pub fn fields(
        ar: &mut FArchive<'a>,
        names: &FNameMap,
        version: i32,
    ) -> Result<Vec<Self>, String> {
        let mut fields = Vec::new();
        if version < 1012 {
            if !(1004..=1010).contains(&version) {
                return Err(format!("Unsupported legacy tag version {version}"));
            }
            while let Some((mut tag, size)) =
                Self::legacy(ar, names).map_err(|e| format!("Legacy tag failed: {e}"))?
            {
                tag.data = ar
                    .take(size)
                    .map_err(|e| format!("Legacy {} failed: {e}", tag.name))?;
                fields.push(tag);
            }
            return Ok(fields);
        }
        loop {
            let name = names
                .resolve(ar)
                .map_err(|e| format!("Field at {} failed: {e}", ar.position))?;
            if name == "None" {
                return Ok(fields);
            }
            let types =
                Self::type_name(ar, names).map_err(|e| format!("{name} type failed: {e}"))?;
            let size = ar
                .count("property size")
                .map_err(|e| format!("{name} length failed: {e}"))?;
            let (flags, index) =
                Self::attributes(ar).map_err(|e| format!("{name} attributes failed: {e}"))?;
            let data = ar
                .take(size)
                .map_err(|e| format!("{name} payload failed: {e}"))?;
            fields.push(Self {
                name,
                types,
                index,
                flags,
                data,
            });
        }
    }

    /// Resolve a tagged export within a standalone versioned editor package.
    pub fn read(
        bytes: &'a [u8],
        package: &FPackage,
        export: &FObjectExport,
    ) -> Result<Vec<Self>, String> {
        if package.summary.flags & 0x2000 != 0 {
            return Err("Unversioned properties are unsupported".into());
        }
        let version = package.summary.ue5;
        if version < 1010 {
            let class = package
                .object(export.class)
                .map_err(|e| format!("Legacy class failed: {e}"))?;
            if class != "BodySetup" {
                return Err(format!("No script range for {class} at version {version}"));
            }
            let end = export
                .offset
                .checked_add(export.size)
                .ok_or("Body setup overflow")?;
            let data = bytes
                .get(export.offset as usize..end as usize)
                .ok_or("Missing body setup payload")?;
            return Self::fields(&mut FArchive::new(data), &package.names, version)
                .map_err(|e| format!("Legacy body failed: {e}"));
        }
        if export.script.is_empty() {
            return Ok(Vec::new());
        }
        let at = |n: u64| {
            export
                .offset
                .checked_add(n)
                .and_then(|x| usize::try_from(x).ok())
        };
        let start = at(export.script.start).ok_or("Script start overflow")?;
        let end = at(export.script.end).ok_or("Script end overflow")?;
        let data = bytes
            .get(start..end)
            .ok_or_else(|| format!("Missing script payload {start}..{end}"))?;
        let mut ar = FArchive::new(data);
        let control = if version < 1011 {
            0
        } else {
            ar.take(1)
                .map_err(|e| format!("Serialization control failed: {e}"))?[0]
        };
        if control & !2 != 0 {
            return Err(format!("Unsupported class extension {control:#x}"));
        }
        if control & 2 != 0 {
            ar.take(1)
                .map_err(|e| format!("Class override failed: {e}"))?;
        }
        let fields = Self::fields(&mut ar, &package.names, version)
            .map_err(|e| format!("{} properties failed: {e}", export.name))?;
        if ar.position != data.len() {
            return Err(format!(
                "{} trailing script bytes for {}",
                data.len() - ar.position,
                export.name
            ));
        }
        Ok(fields)
    }
}

impl FPackage {
    /// Resolve an object's signed package index without accessing an invalid row.
    pub fn object(&self, index: i32) -> Result<&str, String> {
        if index == 0 {
            return Ok("None");
        }
        let row = index.unsigned_abs() as usize - 1;
        if index < 0 {
            self.imports.get(row).map(|i| i.name.as_str())
        } else {
            self.exports.get(row).map(|e| e.name.as_str())
        }
        .ok_or_else(|| format!("Invalid object index {index}"))
    }
}
