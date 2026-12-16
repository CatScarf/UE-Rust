use crate::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

pub struct UObjectRedirector;

impl UObjectRedirector {
    /// Resolve a standalone redirector's native destination after the UObject property stream.
    pub fn destination<'a>(bytes: &[u8], package: &'a FPackage) -> Result<Option<&'a str>, String> {
        for export in package.exports.iter().filter(|e| e.outer == 0) {
            let class = package
                .object(export.class)
                .map_err(|e| format!("Resolve redirector class for {}: {e}", export.name))?;
            if class != "ObjectRedirector" {
                continue;
            }
            let end = export
                .offset
                .checked_add(export.size)
                .ok_or("Redirector range overflow")?;
            let data = bytes
                .get(export.offset as usize..end as usize)
                .ok_or("Missing redirector export payload")?;
            let mut ar = FArchive::new(data);
            FPropertyTag::fields(&mut ar, &package.names, package.summary.property_version())
                .map_err(|e| format!("Read redirector {}: {e}", export.name))?;
            if ar
                .boolean()
                .map_err(|e| format!("Read object GUID flag: {e}"))?
            {
                ar.guid()
                    .map_err(|e| format!("Read redirector GUID: {e}"))?;
            }
            let index = ar
                .i32("DestinationObject")
                .map_err(|e| format!("Read destination of {}: {e}", export.name))?;
            if ar.position != data.len() || index >= 0 {
                return Err(format!(
                    "Invalid external redirector {} to {index}",
                    export.name
                ));
            }
            return package
                .imported_package(index)
                .map_err(|e| format!("Resolve redirector {}: {e}", export.name))?
                .map(Some)
                .ok_or_else(|| format!("Missing destination of {}", export.name));
        }
        Ok(None)
    }
}
