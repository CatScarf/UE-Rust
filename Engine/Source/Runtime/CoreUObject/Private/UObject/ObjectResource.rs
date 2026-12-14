use super::package::{FPackageFileSummary, Table};
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FNameMap(pub Vec<String>);

impl FNameMap {
    /// Load each serialized name and consume its two 16-bit hashes.
    pub fn read(ar: &mut FArchive<'_>, table: Table, ue4: i32) -> Result<Self, String> {
        ar.seek(table.offset)
            .map_err(|e| format!("Name seek failed: {e}"))?;
        let mut names = Vec::new();
        for i in 0..table.count {
            names.push(ar.string().map_err(|e| format!("Name {i} failed: {e}"))?);
            if ue4 >= 504 {
                ar.take(4)
                    .map_err(|e| format!("Name {i} hashes failed: {e}"))?;
            }
        }
        Ok(Self(names))
    }

    /// Resolve an indexed FName with its internal number bias.
    pub fn resolve(&self, ar: &mut FArchive<'_>) -> Result<String, String> {
        let index = ar
            .count("name index")
            .map_err(|e| format!("Bad FName index: {e}"))?;
        let n = ar
            .count("name number")
            .map_err(|e| format!("Bad FName number: {e}"))?;
        let value = self
            .0
            .get(index)
            .ok_or_else(|| format!("Name index {index} outside {} entries", self.0.len()))?;
        Ok(if n == 0 {
            value.clone()
        } else {
            format!("{value}_{}", n - 1)
        })
    }
}

#[derive(Debug)]
pub struct FObjectImport {
    pub class_package: String,
    pub class_name: String,
    pub outer: i32,
    pub name: String,
    pub package: String,
    pub optional: bool,
}

impl FObjectImport {
    /// Resolve editor imports including package names and optional-resource flags.
    pub fn read(
        ar: &mut FArchive<'_>,
        s: &FPackageFileSummary,
        map: &FNameMap,
    ) -> Result<Vec<Self>, String> {
        ar.seek(s.imports.offset)
            .map_err(|e| format!("Import seek failed: {e}"))?;
        let mut rows = Vec::new();
        for i in 0..s.imports.count {
            let class_package = map
                .resolve(ar)
                .map_err(|e| format!("Import {i} class package: {e}"))?;
            let class_name = map
                .resolve(ar)
                .map_err(|e| format!("Import {i} class name: {e}"))?;
            let outer = ar
                .i32("outer")
                .map_err(|e| format!("Import {i} outer: {e}"))?;
            let name = map
                .resolve(ar)
                .map_err(|e| format!("Import {i} name: {e}"))?;
            let package = if s.ue4 >= 520 && s.flags & 0x80000000 == 0 {
                map.resolve(ar)
                    .map_err(|e| format!("Import {i} package: {e}"))?
            } else {
                String::new()
            };
            let optional = s.ue5 >= 1003
                && ar
                    .i32("optional")
                    .map_err(|e| format!("Import {i} optional: {e}"))?
                    != 0;
            rows.push(Self {
                class_package,
                class_name,
                outer,
                name,
                package,
                optional,
            });
        }
        Ok(rows)
    }
}

#[derive(Debug)]
pub struct FObjectExport {
    pub class: i32,
    pub super_index: i32,
    pub template_index: i32,
    pub outer: i32,
    pub name: String,
    pub offset: u64,
    pub size: u64,
    pub asset: bool,
    pub script: std::ops::Range<u64>,
}

impl FObjectExport {
    /// Read the signed 64-bit payload locator and reject negative values.
    fn location(ar: &mut FArchive<'_>) -> Result<u64, String> {
        let data = ar
            .take(8)
            .map_err(|e| format!("Payload locator failed: {e}"))?;
        let bytes = data
            .try_into()
            .map_err(|e| format!("Invalid locator width: {e}"))?;
        u64::try_from(i64::from_le_bytes(bytes))
            .map_err(|e| format!("Negative payload locator: {e}"))
    }

    /// Traverse version-gated export records and retain names, classes and payload spans.
    pub fn read(
        ar: &mut FArchive<'_>,
        s: &FPackageFileSummary,
        map: &FNameMap,
    ) -> Result<Vec<Self>, String> {
        ar.seek(s.exports.offset)
            .map_err(|e| format!("Export seek failed: {e}"))?;
        let mut rows = Vec::new();
        for i in 0..s.exports.count {
            let class = ar
                .i32("class")
                .map_err(|e| format!("Export {i} class: {e}"))?;
            let super_index = ar
                .i32("super")
                .map_err(|e| format!("Export {i} super: {e}"))?;
            let template_index = if s.ue4 >= 508 {
                ar.i32("template")
                    .map_err(|e| format!("Export {i} template: {e}"))?
            } else {
                0
            };
            let outer = ar
                .i32("outer")
                .map_err(|e| format!("Export {i} outer: {e}"))?;
            let name = map
                .resolve(ar)
                .map_err(|e| format!("Export {i} name: {e}"))?;
            let flags = ar
                .i32("object flags")
                .map_err(|e| format!("Export {i} flags: {e}"))?;
            let locator = |input: &mut FArchive<'_>| {
                if s.ue4 >= 511 {
                    Self::location(input)
                } else {
                    input
                        .count("serial location")
                        .map(|v| v as u64)
                        .map_err(|e| format!("32-bit serial location: {e}"))
                }
            };
            let size = locator(ar).map_err(|e| format!("Export {i} size: {e}"))?;
            let offset = locator(ar).map_err(|e| format!("Export {i} offset: {e}"))?;
            let extra = 16 * usize::from(s.ue5 < 1005) + 4 * usize::from(s.ue5 >= 1006);
            ar.take(16 + 4 * usize::from(s.ue4 >= 365) + extra)
                .map_err(|e| format!("Export {i} editor flags: {e}"))?;
            let asset = if s.ue4 >= 485 {
                ar.i32("asset")
                    .map_err(|e| format!("Export {i} asset marker: {e}"))?
                    != 0
            } else {
                const PUBLIC: i32 = 1;
                const CLASS_DEFAULT: i32 = 0x10;
                const TRANSIENT: i32 = 0x40;
                outer == 0 && flags & (PUBLIC | CLASS_DEFAULT | TRANSIENT) == PUBLIC
            };
            ar.take(20 * usize::from(s.ue4 >= 507) + 4 * usize::from(s.ue5 >= 1003))
                .map_err(|e| format!("Export {i} dependencies: {e}"))?;
            let script = if s.ue5 >= 1010 && s.flags & 0x2000 == 0 {
                let start =
                    Self::location(ar).map_err(|e| format!("Export {i} script start: {e}"))?;
                let end = Self::location(ar).map_err(|e| format!("Export {i} script end: {e}"))?;
                if start > end || end > size {
                    return Err(format!(
                        "Export {i} script {start}..{end} outside {size} bytes"
                    ));
                }
                start..end
            } else {
                0..0
            };
            rows.push(Self {
                class,
                super_index,
                template_index,
                outer,
                name,
                offset,
                size,
                asset,
                script,
            });
        }
        Ok(rows)
    }
}
