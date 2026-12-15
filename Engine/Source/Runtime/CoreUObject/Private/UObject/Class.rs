use crate::{field::FSerializedProperty, package::FPackage, resource::FObjectExport};
use ue_core::archive::FArchive;

struct FStructData<'a> {
    ar: FArchive<'a>,
    size: usize,
    super_index: i32,
    children: Vec<i32>,
    properties: Vec<FSerializedProperty>,
}

impl<'a> FStructData<'a> {
    /// Follow the pre-FField linked child chain, retaining the original parameter order.
    fn legacy(
        bytes: &[u8],
        package: &FPackage,
        export: &FObjectExport,
        data: &'a [u8],
    ) -> Result<Self, String> {
        let mut ar = FArchive::new(data);
        let (_, super_index) =
            Self::legacy_header(&mut ar, package).map_err(|e| format!("Function prefix: {e}"))?;
        package
            .object(super_index)
            .map_err(|e| format!("Superclass: {e}"))?;
        let mut next = ar
            .i32("children")
            .map_err(|e| format!("First field: {e}"))?;
        let mut children = Vec::new();
        let mut properties = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        while next != 0 {
            if !seen.insert(next) {
                return Err(format!("Cyclic field {next}"));
            }
            let slot = usize::try_from(next).map_err(|e| format!("Local field index: {e}"))?;
            let field = package
                .exports
                .get(slot - 1)
                .ok_or("Invalid field export")?;
            if field.outer <= 0
                || package
                    .exports
                    .get(field.outer as usize - 1)
                    .is_none_or(|owner| !std::ptr::eq(owner, export))
            {
                return Err(format!("Orphaned field {}", field.name));
            }
            children.push(next);
            let payload = bytes
                .get(field.offset as usize..)
                .and_then(|s| s.get(..field.size as usize))
                .ok_or("Truncated field")?;
            let mut source = FArchive::new(payload);
            let (link, dim) = Self::legacy_header(&mut source, package)
                .map_err(|e| format!("Property {}: {e}", field.name))?;
            next = link;
            if package.object(field.class) == Ok("Function") {
                continue;
            }
            let mut property = FSerializedProperty::legacy(&mut source, package, field, dim)
                .map_err(|e| format!("Read {}: {e}", field.name))?;
            Self::legacy_inner(bytes, package, slot as i32, &mut property, 0)
                .map_err(|e| format!("Read elements of {}: {e}", field.name))?;
            properties.push(property);
        }
        Ok(Self {
            ar,
            size: data.len(),
            super_index,
            children,
            properties,
        })
    }

    /// Resolve array element descriptors serialized as nested property exports.
    fn legacy_inner(
        bytes: &[u8],
        package: &FPackage,
        owner: i32,
        property: &mut FSerializedProperty,
        depth: u8,
    ) -> Result<(), String> {
        if property.kind != "ArrayProperty" {
            return Ok(());
        }
        if depth >= 32 {
            return Err("Too many nested array properties".into());
        }
        let &index = property.references.first().ok_or("No array inner index")?;
        let inner = usize::try_from(index)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| package.exports.get(i))
            .filter(|f| f.outer == owner)
            .ok_or_else(|| format!("Invalid inner field {index} on {owner}"))?;
        let data = bytes
            .get(inner.offset as usize..)
            .and_then(|s| s.get(..inner.size as usize))
            .ok_or("Inner field out of range")?;
        let mut source = FArchive::new(data);
        let (_, dim) = Self::legacy_header(&mut source, package)
            .map_err(|e| format!("Array inner header: {e}"))?;
        let mut item = FSerializedProperty::legacy(&mut source, package, inner, dim)
            .map_err(|e| format!("Array element type: {e}"))?;
        Self::legacy_inner(bytes, package, index, &mut item, depth + 1)
            .map_err(|e| format!("Inner array: {e}"))?;
        property.inner.push(item);
        Ok(())
    }

    /// Consume the UObject tag stream, optional GUID, UField link and first derived word.
    fn legacy_header(ar: &mut FArchive<'_>, package: &FPackage) -> Result<(i32, i32), String> {
        crate::property::FPropertyTag::fields(
            ar,
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("UObject tags: {e}"))?;
        if ar.boolean().map_err(|e| format!("Object GUID flag: {e}"))? {
            ar.guid().map_err(|e| format!("Object GUID: {e}"))?;
        }
        Ok((
            ar.i32("next field")
                .map_err(|e| format!("Field link: {e}"))?,
            ar.i32("derived field")
                .map_err(|e| format!("Field payload: {e}"))?,
        ))
    }

    /// Decode the UStruct prefix shared by functions and generated classes.
    fn read(bytes: &'a [u8], package: &FPackage, export: &FObjectExport) -> Result<Self, String> {
        let offset = usize::try_from(export.offset).map_err(|e| format!("Struct offset: {e}"))?;
        let size = usize::try_from(export.size).map_err(|e| format!("Struct size: {e}"))?;
        let data = bytes
            .get(offset..)
            .and_then(|b| b.get(..size))
            .ok_or("Truncated struct export")?;
        if matches!(package.summary.property_version(), 425 | 498 | 506 | 510) {
            return Self::legacy(bytes, package, export, data)
                .map_err(|e| format!("Legacy {}: {e}", export.name));
        }
        let mut ar = FArchive::new(data);
        if package.summary.ue5 < 1010 {
            crate::property::FPropertyTag::fields(
                &mut ar,
                &package.names,
                package.summary.property_version(),
            )
            .map_err(|e| format!("Tagged fields for {}: {e}", export.name))?;
        } else {
            let start = usize::try_from(export.script.end)
                .map_err(|e| format!("Tagged property extent: {e}"))?;
            ar.seek(start)
                .map_err(|e| format!("Skip tagged data: {e}"))?;
        }
        if ar
            .boolean()
            .map_err(|e| format!("Struct GUID marker: {e}"))?
        {
            ar.guid().map_err(|e| format!("Struct GUID: {e}"))?;
        }
        let super_index = ar
            .i32("super struct")
            .map_err(|e| format!("Read superclass: {e}"))?;
        package
            .object(super_index)
            .map_err(|e| format!("Resolve super struct: {e}"))?;
        let count = ar
            .count("child count")
            .map_err(|e| format!("Child table: {e}"))?;
        let mut children = Vec::new();
        for i in 0..count {
            let index = ar
                .i32("child index")
                .map_err(|e| format!("Child {i}: {e}"))?;
            package
                .object(index)
                .map_err(|e| format!("Resolve child {i}: {e}"))?;
            children.push(index);
        }
        let count = ar
            .count("property count")
            .map_err(|e| format!("Struct fields: {e}"))?;
        let mut properties = Vec::new();
        for i in 0..count {
            properties.push(
                FSerializedProperty::read(&mut ar, package, 0)
                    .map_err(|e| format!("Field {i}/{count} at {}: {e}", ar.position))?,
            );
        }
        Ok(Self {
            ar,
            size,
            super_index,
            children,
            properties,
        })
    }
}

impl FPackage {
    /// Resolve the class default object within the exporting package.
    pub fn class_default_object(&self, owner: i32) -> Result<&FObjectExport, String> {
        let name = self
            .object(owner)
            .map_err(|e| format!("Default object owner: {e}"))?;
        let expected = format!("Default__{name}");
        self.exports
            .iter()
            .find(|e| e.outer == 0 && e.class == owner && e.name.eq_ignore_ascii_case(&expected))
            .ok_or_else(|| format!("Missing {expected}"))
    }

    /// Initialize declared Blueprint scalars before applying the serialized class default object.
    pub fn class_defaults(
        &self,
        bytes: &[u8],
        owner: i32,
    ) -> Result<std::collections::BTreeMap<String, crate::frame::Value>, String> {
        use crate::frame::Value;
        let index = usize::try_from(owner)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .ok_or_else(|| format!("Invalid class index {owner}"))?;
        let export = self.exports.get(index).ok_or("Missing class export")?;
        if self
            .object(export.class)
            .map_err(|e| format!("Class kind: {e}"))?
            != "BlueprintGeneratedClass"
        {
            return Err(format!("Expected a generated class at {owner}"));
        }
        let data = FStructData::read(bytes, self, export)
            .map_err(|e| format!("Class fields of {}: {e}", export.name))?;
        let mut fields = std::collections::BTreeMap::new();
        for field in data.properties {
            let value = match field.kind.as_str() {
                "BoolProperty" => Value::Bool(false),
                "ArrayProperty" => Value::Array(crate::frame::FScriptArray::empty(
                    field
                        .inner
                        .first()
                        .ok_or("Missing array type")?
                        .kind
                        .as_str(),
                )),
                "ObjectProperty" | "ClassProperty" => Value::Object(0),
                "IntProperty" | "ByteProperty" | "EnumProperty" => Value::Int(0),
                "FloatProperty" => Value::Float(0.),
                "DoubleProperty" => Value::Double(0.),
                "StrProperty" => Value::String(String::new()),
                _ => continue,
            };
            fields.insert(field.name, value);
        }
        let cdo = self
            .class_default_object(owner)
            .map_err(|e| format!("Class defaults: {e}"))?;
        for tag in crate::property::FPropertyTag::read(bytes, self, cdo)
            .map_err(|e| format!("Read {}: {e}", cdo.name))?
        {
            let mut ar = FArchive::new(tag.data);
            let value = match tag.types.first().map(String::as_str) {
                Some("BoolProperty") => Value::Bool(tag.flags & 0x10 != 0),
                Some("ObjectProperty" | "ClassProperty") => Value::Object(
                    ar.i32(&tag.name)
                        .map_err(|e| format!("Default object: {e}"))?,
                ),
                Some("ByteProperty" | "EnumProperty") if tag.data.len() == 1 => {
                    Value::Int(tag.data[0].into())
                }
                Some("IntProperty") => Value::Int(
                    ar.i32(&tag.name)
                        .map_err(|e| format!("Default integer: {e}"))?,
                ),
                Some("FloatProperty") => Value::Float(f32::from_le_bytes(
                    tag.data
                        .try_into()
                        .map_err(|e| format!("Float {}: {e}", tag.name))?,
                )),
                Some("DoubleProperty") => Value::Double(f64::from_le_bytes(
                    tag.data
                        .try_into()
                        .map_err(|e| format!("Double {}: {e}", tag.name))?,
                )),
                Some("StrProperty") => Value::String(
                    ar.string()
                        .map_err(|e| format!("Default string {}: {e}", tag.name))?,
                ),
                _ => continue,
            };
            fields.insert(tag.name, value);
        }
        Ok(fields)
    }
}

#[derive(Debug)]
pub struct UFunction<'a> {
    pub name: String,
    pub owner: i32,
    pub super_function: i32,
    pub children: Vec<i32>,
    pub properties: Vec<FSerializedProperty>,
    pub script: &'a [u8],
    pub bytecode_size: usize,
    pub flags: u32,
    pub event_graph_function: i32,
    pub event_graph_offset: i32,
}

impl<'a> UFunction<'a> {
    /// Decode serialized expressions using the package that owns the referenced fields.
    pub fn bytecode(&self, package: &FPackage) -> Result<crate::script::FScript<'a>, String> {
        crate::script::FScript::load(self, package)
            .map_err(|e| format!("Decode {}: {e}", self.name))
    }

    /// Read native UFunction data following the tagged UObject property range in an editor export.
    pub fn read(
        bytes: &'a [u8],
        package: &FPackage,
        export: &FObjectExport,
    ) -> Result<Self, String> {
        if (package.summary.ue5 < 1002
            && !matches!(package.summary.property_version(), 425 | 498 | 506 | 510))
            || package.summary.flags & 0x8000_2200 != 0
        {
            return Err("Expected versioned UE editor script data".into());
        }
        let class = package
            .object(export.class)
            .map_err(|e| format!("Function export class: {e}"))?;
        if class != "Function" {
            return Err(format!("Expected Function, found {class}"));
        }
        let FStructData {
            mut ar,
            size,
            super_index: super_function,
            children,
            properties,
        } = FStructData::read(bytes, package, export)
            .map_err(|e| format!("Function {}: {e}", export.name))?;
        let bytecode_size = ar
            .count("bytecode size")
            .map_err(|e| format!("VM size: {e}"))?;
        let storage = ar
            .count("script storage")
            .map_err(|e| format!("Serialized size: {e}"))?;
        let script = ar.take(storage).map_err(|e| format!("Script body: {e}"))?;
        if script.is_empty() != (bytecode_size == 0)
            || script.last().is_some_and(|&token| token != 0x53)
        {
            return Err(format!(
                "Invalid script termination, {storage} stored bytes, {bytecode_size} VM bytes"
            ));
        }
        let flags = ar
            .i32("function flags")
            .map_err(|e| format!("Function attributes: {e}"))? as u32;
        if flags & 0x40 != 0 {
            ar.take(2).map_err(|e| format!("Replication offset: {e}"))?;
        }
        let (event_graph_function, event_graph_offset) =
            if package.summary.property_version() == 425 {
                (0, 0)
            } else {
                let event_graph_function = ar
                    .i32("event graph")
                    .map_err(|e| format!("Event dispatch target: {e}"))?;
                package
                    .object(event_graph_function)
                    .map_err(|e| format!("Resolve graph: {e}"))?;
                let event_graph_offset = ar
                    .i32("event offset")
                    .map_err(|e| format!("Graph entry: {e}"))?;

                (event_graph_function, event_graph_offset)
            };
        if ar.position != size {
            return Err(format!(
                "Unexpected function tail {} bytes",
                size - ar.position
            ));
        }
        Ok(Self {
            name: export.name.clone(),
            owner: export.outer,
            super_function,
            children,
            properties,
            script,
            bytecode_size,
            flags,
            event_graph_function,
            event_graph_offset,
        })
    }
}
