use crate::convex::FKConvexElem;
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Debug, Default)]
pub struct UBodySetup {
    pub hulls: Vec<FKConvexElem>,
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
            let Some(agg) = fields.iter().find(|p| p.name == "AggGeom") else {
                continue;
            };
            let mut ar = FArchive::new(agg.data);
            let parts = FPropertyTag::fields(&mut ar, &package.names, package.summary.ue5)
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
                if package.summary.ue5 >= 1012
                    && part.types.get(2).map(String::as_str) != Some(kind)
                {
                    return Err(format!("Expected {kind} elements"));
                }
                let mut data = FArchive::new(part.data);
                let count = data
                    .count("collision shapes")
                    .map_err(|e| format!("Hull count failed: {e}"))?;
                if package.summary.ue5 < 1012 {
                    let (inner, _) =
                        FPropertyTag::legacy(&mut data, &package.names, package.summary.ue5)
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
                            package.summary.ue5,
                        )
                        .map(|b| b.hull())
                    } else {
                        FKConvexElem::read(&mut data, &package.names, package.summary.ue5)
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
