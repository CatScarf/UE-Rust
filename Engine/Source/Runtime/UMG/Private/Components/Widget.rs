use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

pub(super) struct FWidgetProperties<'a> {
    package: &'a FPackage,
    fields: Vec<FPropertyTag<'a>>,
}

impl<'a> FWidgetProperties<'a> {
    /// Read tagged widget fields using the owning Blueprint package's property version.
    pub fn read(package: &'a FPackage, bytes: &'a [u8], id: i32) -> Result<Self, String> {
        let export = usize::try_from(id)
            .ok()
            .and_then(|v| v.checked_sub(1))
            .and_then(|i| package.exports.get(i))
            .ok_or_else(|| format!("Unresolved widget export {id}"))?;
        let fields = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("Widget {}: {e}", export.name))?;
        Ok(Self { package, fields })
    }

    /// Find a serialized override without replacing class defaults for absent fields.
    pub fn field(&self, key: &str) -> Option<&FPropertyTag<'a>> {
        self.fields.iter().find(|t| t.name == key)
    }

    /// Descend into a tagged struct, keeping the package name map in scope.
    pub fn nested(&self, key: &str) -> Result<Self, String> {
        let Some(tag) = self.field(key) else {
            return Ok(Self {
                package: self.package,
                fields: Vec::new(),
            });
        };
        let mut ar = FArchive::new(tag.data);
        let fields = FPropertyTag::fields(
            &mut ar,
            &self.package.names,
            self.package.summary.property_version(),
        )
        .map_err(|e| format!("Widget struct {key}: {e}"))?;
        if ar.position != tag.data.len() {
            return Err(format!("Unexpected trailing {key} fields"));
        }
        Ok(Self {
            package: self.package,
            fields,
        })
    }

    /// Resolve a stored name or enum with its original number.
    pub fn name(&self, key: &str) -> Result<Option<String>, String> {
        self.field(key)
            .map(|t| self.package.names.resolve(&mut FArchive::new(t.data)))
            .transpose()
            .map_err(|e| format!("Read widget name {key}: {e}"))
    }

    /// Decode a signed property or package index.
    pub fn int(&self, key: &str, default: i32) -> Result<i32, String> {
        let Some(tag) = self.field(key) else {
            return Ok(default);
        };
        let value = tag
            .data
            .try_into()
            .map_err(|e| format!("Widget integer {key}: {e}"))?;
        Ok(i32::from_le_bytes(value))
    }

    /// Read scalar and color channels stored as little-endian floats.
    pub fn floats<const N: usize>(&self, key: &str, default: [f32; N]) -> Result<[f32; N], String> {
        let Some(tag) = self.field(key) else {
            return Ok(default);
        };
        let (rows, tail) = tag.data.as_chunks::<4>();
        if !tail.is_empty() || rows.len() != N {
            return Err(format!("Expected {N} floats for {key}"));
        }
        let result = std::array::from_fn(|i| f32::from_le_bytes(rows[i]));
        if !result.iter().all(|v| v.is_finite()) {
            return Err(format!("Non-finite {key}"));
        }
        Ok(result)
    }

    /// Accept native FVector2D values from before and after large world coordinates.
    pub fn vector(&self, key: &str, default: [f32; 2]) -> Result<[f32; 2], String> {
        let Some(tag) = self.field(key) else {
            return Ok(default);
        };
        if tag.data.len() == 8 {
            return self
                .floats(key, default)
                .map_err(|e| format!("Vector {key}: {e}"));
        }
        if tag.data.len() != 16 {
            return Err(format!("Invalid vector {key}"));
        }
        let result = FArchive::new(tag.data)
            .doubles::<2>()
            .map_err(|e| format!("Vector {key}: {e}"))?
            .map(|v| v as f32);
        if !result.iter().all(|v| v.is_finite()) {
            return Err(format!("Non-finite {key} vector"));
        }
        Ok(result)
    }

    /// Preserve child order from the panel instead of package export order.
    pub fn slots(&self) -> Result<Vec<i32>, String> {
        let Some(tag) = self.field("Slots") else {
            return Ok(Vec::new());
        };
        let mut ar = FArchive::new(tag.data);
        let size = ar.count("Slots").map_err(|e| format!("Slot array: {e}"))?;
        let (items, tail) = tag.data[ar.position..].as_chunks::<4>();
        if size != items.len() || !tail.is_empty() {
            return Err(format!("Malformed panel with {size} slots"));
        }
        Ok(items.iter().copied().map(i32::from_le_bytes).collect())
    }

    /// Exclude hidden and collapsed widgets from the paint pass.
    pub fn visible(&self) -> Result<bool, String> {
        let name = self
            .name("Visibility")
            .map_err(|e| format!("Visibility: {e}"))?;
        Ok(!name
            .as_deref()
            .is_some_and(|v| matches!(v.rsplit("::").next(), Some("Hidden" | "Collapsed"))))
    }
}
