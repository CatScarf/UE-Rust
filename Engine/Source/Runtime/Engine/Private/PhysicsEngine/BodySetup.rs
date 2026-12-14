use crate::convex::FKConvexElem;
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Debug, Default)]
pub struct UBodySetup {
    pub hulls: Vec<FKConvexElem>,
    pub use_complex_as_simple: bool,
    pub use_simple_as_complex: bool,
}

impl UBodySetup {
    /// Decode saved box and convex collision elements from one static mesh body setup.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let mut result = Self::default();
        for export in &package.exports {
            if package
                .object(export.class)
                .map_err(|e| format!("Body class failed: {e}"))?
                != "BodySetup"
            {
                continue;
            }
            let fields = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Body properties failed: {e}"))?;
            if let Some(flag) = fields.iter().find(|tag| tag.name == "CollisionTraceFlag") {
                let mode = package
                    .names
                    .resolve(&mut FArchive::new(flag.data))
                    .map_err(|e| format!("Trace policy: {e}"))?;
                result.use_complex_as_simple = mode.ends_with("CTF_UseComplexAsSimple");
                result.use_simple_as_complex = mode.ends_with("CTF_UseSimpleAsComplex");
            }
            let Some(agg) = fields.iter().find(|p| p.name == "AggGeom") else {
                continue;
            };
            let mut ar = FArchive::new(agg.data);
            let parts =
                FPropertyTag::fields(&mut ar, &package.names, package.summary.property_version())
                    .map_err(|e| format!("Aggregate geometry failed: {e}"))?;
            for part in &parts {
                let kind = match part.name.as_str() {
                    "ConvexElems" => "KConvexElem",
                    "BoxElems" => "KBoxElem",
                    _ => continue,
                };
                if part.types.first().map(String::as_str) != Some("ArrayProperty") {
                    return Err(format!("Expected array for {kind}"));
                }
                if package.summary.property_version() >= 1012
                    && part.types.get(2).map(String::as_str) != Some(kind)
                {
                    return Err(format!("Expected {kind} elements"));
                }
                let mut data = FArchive::new(part.data);
                let count = data
                    .count("collision shapes")
                    .map_err(|e| format!("Hull count failed: {e}"))?;
                if (500..1012).contains(&package.summary.property_version()) {
                    let (inner, _) = FPropertyTag::legacy(
                        &mut data,
                        &package.names,
                        package.summary.property_version(),
                    )
                    .map_err(|e| format!("Hull type failed: {e}"))?
                    .ok_or("Missing shape inner type")?;
                    if inner.types.get(1).map(String::as_str) != Some(kind) {
                        return Err("Unsupported shape array".into());
                    }
                }
                for i in 0..count {
                    let hull = if kind == "KBoxElem" {
                        crate::box_elem::FKBoxElem::read(
                            &mut data,
                            &package.names,
                            package.summary.property_version(),
                        )
                        .map(|b| b.hull())
                    } else {
                        FKConvexElem::read(
                            &mut data,
                            &package.names,
                            package.summary.property_version(),
                        )
                    };
                    result
                        .hulls
                        .push(hull.map_err(|e| format!("{kind} {i} failed: {e}"))?);
                }
                if data.position != part.data.len() {
                    return Err(format!("Extra bytes after {count} hulls"));
                }
            }
        }
        Ok(result)
    }
}
