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
            result
                .read_export(bytes, package, export)
                .map_err(|e| format!("Body {}: {e}", export.name))?;
        }
        Ok(result)
    }

    /// Read convex collision hulls from an explicit BodySetup export index inside a package.
    pub(crate) fn from_export(
        bytes: &[u8],
        package: &FPackage,
        id: i32,
    ) -> Result<Vec<FKConvexElem>, String> {
        if id <= 0 {
            return Ok(Vec::new());
        }
        let export =
            crate::level::ULevel::export(package, id).map_err(|e| format!("Body {id}: {e}"))?;
        if package.object(export.class) != Ok("BodySetup") {
            return Err(format!("Expected BodySetup at {id}"));
        }
        let mut result = Self::default();
        result
            .read_export(bytes, package, export)
            .map_err(|e| format!("Body {id}: {e}"))?;
        Ok(result.hulls)
    }

    /// Resolve a single owned body without importing unrelated level collision.
    pub(crate) fn procedural(
        bytes: &[u8],
        package: &FPackage,
        owner: i32,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Vec<FKConvexElem>, String> {
        let id = crate::level::ULevel::reference(fields, "ProcMeshBodySetup")
            .map_err(|e| format!("Procedural body index: {e}"))?;
        if id == 0 {
            return Ok(Vec::new());
        }
        let export =
            crate::level::ULevel::export(package, id).map_err(|e| format!("Body {id}: {e}"))?;
        if export.outer != owner || package.object(export.class) != Ok("BodySetup") {
            return Err(format!("Invalid body {id} for component {owner}"));
        }
        let mut result = Self::default();
        result
            .read_export(bytes, package, export)
            .map_err(|e| format!("Procedural body {id}: {e}"))?;
        Ok(result.hulls)
    }

    /// Compute local half-extents and center from a referenced brush body setup export.
    pub(crate) fn bounds(
        bytes: &[u8],
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
        field: &str,
    ) -> Result<Option<crate::partition::FWorldPartitionRelativeBounds>, String> {
        let id = crate::level::ULevel::reference(fields, field)
            .map_err(|e| format!("Body reference {field}: {e}"))?;
        if id <= 0 {
            return Ok(None);
        }
        let export =
            crate::level::ULevel::export(package, id).map_err(|e| format!("Body {id}: {e}"))?;
        if package.object(export.class) != Ok("BodySetup") {
            return Err(format!("Expected BodySetup at {id}"));
        }
        let mut result = Self::default();
        result
            .read_export(bytes, package, export)
            .map_err(|e| format!("Body {id}: {e}"))?;
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for v in result.hulls.iter().flat_map(|h| h.vertices.iter()) {
            for i in 0..3 {
                min[i] = min[i].min(v[i]);
                max[i] = max[i].max(v[i]);
            }
        }
        if !min.into_iter().chain(max).all(f64::is_finite) {
            return Ok(None);
        }
        Ok(Some(crate::partition::FWorldPartitionRelativeBounds {
            center: std::array::from_fn(|i| 0.5 * (min[i] + max[i])),
            rotation: ue_core::transform::FQuat([0., 0., 0., 1.]),
            extents: std::array::from_fn(|i| 0.5 * (max[i] - min[i])),
        }))
    }

    /// Decode aggregate geometry and trace modes from a resolved body export.
    fn read_export(
        &mut self,
        bytes: &[u8],
        package: &FPackage,
        export: &core_uobject::resource::FObjectExport,
    ) -> Result<(), String> {
        let result = self;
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
            return Ok(());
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
        Ok(())
    }
}
