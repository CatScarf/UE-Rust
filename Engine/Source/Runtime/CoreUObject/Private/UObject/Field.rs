use crate::package::FPackage;
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FSerializedProperty {
    pub kind: String,
    pub name: String,
    pub array_dim: usize,
    pub element_size: usize,
    pub flags: u64,
    pub notify: String,
    pub replication_condition: u8,
    pub metadata: Vec<(String, String)>,
    pub references: Vec<i32>,
    pub inner: Vec<Self>,
    pub bool_layout: Option<[u8; 6]>,
}

impl FSerializedProperty {
    /// Decode exported UProperty metadata before fields were inlined into UStruct.
    pub(crate) fn legacy(
        ar: &mut FArchive<'_>,
        package: &FPackage,
        field: &crate::resource::FObjectExport,
        dim: i32,
    ) -> Result<Self, String> {
        let kind = package
            .object(field.class)
            .map_err(|e| format!("Field type: {e}"))?;
        let array_dim = usize::try_from(dim).map_err(|e| format!("Field array dimension: {e}"))?;
        if array_dim == 0 {
            return Err("Empty field dimension".into());
        }
        let flags = u64::from_le_bytes(
            ar.take(8)
                .map_err(|e| format!("Property flags: {e}"))?
                .try_into()
                .map_err(|e| format!("Flag width: {e}"))?,
        );
        let notify = package
            .names
            .resolve(ar)
            .map_err(|e| format!("RepNotify: {e}"))?;
        let mut references = Vec::new();
        let element_size = match kind {
            "BoolProperty" => {
                let layout = ar.take(2).map_err(|e| format!("Boolean layout: {e}"))?;
                usize::from(layout[0])
            }
            "IntProperty" | "FloatProperty" => 4,
            "NameProperty" => 8,
            "TextProperty" => 16,
            "ArrayProperty"
            | "ObjectProperty"
            | "StructProperty"
            | "ByteProperty"
            | "DelegateProperty"
            | "MulticastDelegateProperty" => {
                let target = ar
                    .i32("type")
                    .map_err(|e| format!("Referenced type: {e}"))?;
                package
                    .object(target)
                    .map_err(|e| format!("Property type index: {e}"))?;
                references.push(target);
                match kind {
                    "ArrayProperty" | "DelegateProperty" | "MulticastDelegateProperty" => 16,
                    "ObjectProperty" => 8,
                    "ByteProperty" => 1,
                    _ => 0,
                }
            }
            _ => return Err(format!("Unsupported legacy property {kind}")),
        };
        if ar.position != field.size as usize {
            return Err(format!("Unexpected {kind} field extent {}", ar.position));
        }
        Ok(Self {
            kind: kind.into(),
            name: field.name.clone(),
            array_dim,
            element_size,
            flags,
            notify,
            replication_condition: 0,
            metadata: Vec::new(),
            references,
            inner: Vec::new(),
            bool_layout: None,
        })
    }

    /// Decode the complete property descriptor, including container element types.
    pub(crate) fn read(
        ar: &mut FArchive<'_>,
        package: &FPackage,
        depth: usize,
    ) -> Result<Self, String> {
        if depth >= 32 {
            return Err("Excessive property nesting".into());
        }
        let kind = package
            .names
            .resolve(ar)
            .map_err(|e| format!("Field type: {e}"))?;
        let name = package
            .names
            .resolve(ar)
            .map_err(|e| format!("{kind} field name: {e}"))?;
        ar.i32("field flags")
            .map_err(|e| format!("Read {name} flags: {e}"))?;
        let mut metadata = Vec::new();
        if ar
            .boolean()
            .map_err(|e| format!("Metadata marker on {name}: {e}"))?
        {
            let count = ar
                .count("metadata count")
                .map_err(|e| format!("Metadata on {name}: {e}"))?;
            for i in 0..count {
                let key = package
                    .names
                    .resolve(ar)
                    .map_err(|e| format!("Metadata key {i} on {name}: {e}"))?;
                let value = ar
                    .string()
                    .map_err(|e| format!("Metadata {key} on {name}: {e}"))?;
                metadata.push((key, value));
            }
        }
        let array_dim = ar
            .count("array dimension")
            .map_err(|e| format!("Dimension of {name}: {e}"))?;
        let element_size = ar
            .count("element size")
            .map_err(|e| format!("Size of {name}: {e}"))?;
        let flags = u64::from_le_bytes(
            ar.take(8)
                .map_err(|e| format!("Flags of {name}: {e}"))?
                .try_into()
                .map_err(|e| format!("Property flag width: {e}"))?,
        );
        ar.take(2)
            .map_err(|e| format!("Replication index of {name}: {e}"))?;
        let notify = package
            .names
            .resolve(ar)
            .map_err(|e| format!("Notify function of {name}: {e}"))?;
        let replication_condition = ar
            .take(1)
            .map_err(|e| format!("Replication condition: {e}"))?[0];
        let mut field = Self {
            kind,
            name,
            array_dim,
            element_size,
            flags,
            notify,
            replication_condition,
            metadata,
            references: Vec::new(),
            inner: Vec::new(),
            bool_layout: None,
        };
        field
            .read_type(ar, package, depth)
            .map_err(|e| format!("{} {} at {}: {e}", field.kind, field.name, ar.position))?;
        Ok(field)
    }

    /// Resolve object references and nested fields using the concrete property serializer.
    fn read_type(
        &mut self,
        ar: &mut FArchive<'_>,
        package: &FPackage,
        depth: usize,
    ) -> Result<(), String> {
        let (refs, children) = match self.kind.as_str() {
            "IntProperty" | "Int8Property" | "Int16Property" | "Int64Property"
            | "UInt16Property" | "UInt32Property" | "UInt64Property" | "FloatProperty"
            | "DoubleProperty" | "NameProperty" | "StrProperty" | "TextProperty" => (0, 0),
            "BoolProperty" => {
                self.bool_layout = Some(
                    ar.take(6)
                        .map_err(|e| format!("Boolean layout: {e}"))?
                        .try_into()
                        .map_err(|e| format!("Boolean field width: {e}"))?,
                );
                (0, 0)
            }
            "StructProperty"
            | "ObjectProperty"
            | "WeakObjectProperty"
            | "SoftObjectProperty"
            | "InterfaceProperty"
            | "ByteProperty"
            | "DelegateProperty"
            | "MulticastDelegateProperty"
            | "MulticastInlineDelegateProperty"
            | "MulticastSparseDelegateProperty" => (1, 0),
            "ClassProperty" | "SoftClassProperty" => (2, 0),
            "ArrayProperty" | "SetProperty" => (0, 1),
            "EnumProperty" => (1, 1),
            "MapProperty" => (0, 2),
            other => return Err(format!("Unsupported field type {other}")),
        };
        for i in 0..refs {
            let index = ar
                .i32("field reference")
                .map_err(|e| format!("Reference {i}: {e}"))?;
            package
                .object(index)
                .map_err(|e| format!("Resolve reference {i}: {e}"))?;
            self.references.push(index);
        }
        for i in 0..children {
            self.inner.push(
                Self::read(ar, package, depth + 1).map_err(|e| format!("Inner field {i}: {e}"))?,
            );
        }
        Ok(())
    }

    /// Identify function parameters, including output and return properties.
    pub fn is_parameter(&self) -> bool {
        self.flags & 0x80 != 0
    }
}
