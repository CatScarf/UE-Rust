use super::{FAnimGraphNode, FFields, UAnimBlueprintGeneratedClass};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

pub(super) enum ECopyTarget {
    Rule,
    Axis(usize),
    Field(String),
}

pub(super) struct FExposedValueCopyRecord {
    pub source: String,
    pub target: ECopyTarget,
    pub negate: bool,
    pub active_only: bool,
}

pub(super) struct FExposedValueHandler {
    pub node: usize,
    pub name: String,
    pub function: Option<String>,
    pub copies: Vec<FExposedValueCopyRecord>,
}

struct FPropertyAccessCopy {
    source: String,
    destination: Vec<String>,
    kind: String,
}

struct FPropertyAccessLibrary {
    copies: Vec<FPropertyAccessCopy>,
    axes: [Option<usize>; 2],
    mutable: Vec<String>,
}

/// Read a tagged substructure using its containing package's name and version tables.
fn fields<'a>(tag: &FPropertyTag<'a>, pkg: &FPackage) -> Result<Vec<FPropertyTag<'a>>, String> {
    FPropertyTag::fields(&mut FArchive::new(tag.data), &pkg.names, pkg.summary.ue5)
        .map_err(|e| format!("Struct {}: {e}", tag.name))
}

impl FPropertyAccessLibrary {
    /// Resolve path descriptors to checked spans in the shared segment table.
    fn paths(
        library: &FFields<'_, '_>,
        key: &str,
        segments: &[String],
    ) -> Result<Vec<Vec<String>>, String> {
        let mut result = Vec::new();
        for row in library
            .rows(key, "PropertyAccessPath")
            .map_err(|e| format!("Paths {key}: {e}"))?
        {
            let f = FFields {
                pkg: library.pkg,
                tags: &row,
            };
            let start = f
                .index("PathSegmentStartIndex")
                .map_err(|e| format!("Path start: {e}"))?;
            let count = f
                .index("PathSegmentCount")
                .map_err(|e| format!("Path length: {e}"))?;
            result.push(
                segments
                    .get(start..start + count)
                    .ok_or("Invalid access path")?
                    .to_vec(),
            )
        }
        Ok(result)
    }

    /// Resolve worker-thread unbatched copies for compiled animation graph handlers.
    fn copies(
        extension: &FPropertyTag<'_>,
        pkg: &FPackage,
    ) -> Result<Vec<FPropertyAccessCopy>, String> {
        let tags = fields(extension, pkg).map_err(|e| format!("Property access extension: {e}"))?;
        let library = tags
            .iter()
            .find(|t| t.name == "Library")
            .ok_or("Missing property access library")?;
        let tags = fields(library, pkg).map_err(|e| format!("Access library: {e}"))?;
        let data = FFields { pkg, tags: &tags };
        let mut segments = Vec::new();
        for row in data
            .rows("PathSegments", "PropertyAccessSegment")
            .map_err(|e| format!("Segments: {e}"))?
        {
            let f = FFields { pkg, tags: &row };
            if f.int("Function")
                .map_err(|e| format!("Segment getter: {e}"))?
                != 0
                || f.int("ArrayIndex")
                    .map_err(|e| format!("Segment subscript: {e}"))?
                    != -1
            {
                return Err("Getter and array access paths are unsupported".into());
            }
            segments.push(f.name("Name").map_err(|e| format!("Segment name: {e}"))?);
        }
        let sources =
            Self::paths(&data, "SrcPaths", &segments).map_err(|e| format!("Source paths: {e}"))?;
        let destinations = Self::paths(&data, "DestPaths", &segments)
            .map_err(|e| format!("Destination paths: {e}"))?;
        let batches = data
            .rows("CopyBatchArray", "PropertyAccessCopyBatch")
            .map_err(|e| format!("Copy batches: {e}"))?;
        let batch = FFields {
            pkg,
            tags: batches.first().ok_or("Missing unbatched access copies")?,
        };
        let mut copies = Vec::new();
        for row in batch
            .rows("Copies", "PropertyAccessCopy")
            .map_err(|e| format!("Copy array: {e}"))?
        {
            let f = FFields { pkg, tags: &row };
            let index = f.index("AccessIndex").map_err(|e| format!("Source: {e}"))?;
            let start = f
                .index("DestAccessStartIndex")
                .map_err(|e| format!("Destination: {e}"))?;
            let end = f
                .index("DestAccessEndIndex")
                .map_err(|e| format!("Destination limit: {e}"))?;
            if end != start + 1 {
                return Err(format!("Expected a single destination for copy {index}"));
            }
            let source = sources.get(index).ok_or("Missing access source")?.join(".");
            let destination = destinations
                .get(start)
                .ok_or("Missing access target")?
                .clone();
            let kind = f.name("Type").map_err(|e| format!("Copy type: {e}"))?;
            copies.push(FPropertyAccessCopy {
                source,
                destination,
                kind,
            });
        }
        Ok(copies)
    }

    /// Recover the folded property indices of BlendSpace inputs from reflected type maps.
    fn axes(generated: &FFields<'_, '_>) -> Result<[Option<usize>; 2], String> {
        let pkg = generated.pkg;
        let mut ar = FArchive::new(
            generated
                .get("NodeTypeMap")
                .map_err(|e| format!("Type map: {e}"))?
                .data,
        );
        if ar
            .count("removed structs")
            .map_err(|e| format!("Struct removals: {e}"))?
            != 0
        {
            return Err("Delta node type map".into());
        }
        let count = ar
            .count("node types")
            .map_err(|e| format!("Node type count: {e}"))?;
        for _ in 0..count {
            let id = ar
                .i32("node type")
                .map_err(|e| format!("Type index: {e}"))?;
            let tags = FPropertyTag::fields(&mut ar, &pkg.names, pkg.summary.ue5)
                .map_err(|e| format!("Node struct: {e}"))?;
            if pkg.object(id).map_err(|e| format!("Node type: {e}"))? != "AnimNode_BlendSpacePlayer"
            {
                continue;
            }
            let f = FFields { pkg, tags: &tags };
            let mut names = FArchive::new(
                f.get("NameToIndexMap")
                    .map_err(|e| format!("Property indices: {e}"))?
                    .data,
            );
            if names
                .count("removed names")
                .map_err(|e| format!("Property removals: {e}"))?
                != 0
            {
                return Err("Delta property map".into());
            }
            let n = names
                .count("property count")
                .map_err(|e| format!("Property count: {e}"))?;
            let mut axes = [None; 2];
            for _ in 0..n {
                let name = pkg
                    .names
                    .resolve(&mut names)
                    .map_err(|e| format!("Input property: {e}"))?;
                let slot = names
                    .count("slot")
                    .map_err(|e| format!("Folded slot: {e}"))?;
                match name.as_str() {
                    "X" => axes[0] = Some(slot),
                    "Y" => axes[1] = Some(slot),
                    _ => {}
                }
            }
            return Ok(axes);
        }
        Ok([None; 2])
    }

    /// Resolve mutable scalar destinations through the high-bit tagged node data entries.
    fn axis(&self, field: &str, entries: &FFields<'_, '_>) -> Result<usize, String> {
        let mut ar = FArchive::new(
            entries
                .get("Entries")
                .map_err(|e| format!("Node entries: {e}"))?
                .data,
        );
        let count = ar
            .count("data entries")
            .map_err(|e| format!("Node entries: {e}"))?;
        for i in 0..count {
            let encoded = ar.i32("entry").map_err(|e| format!("Node entry: {e}"))?;
            if encoded >= 0 || encoded == -1 {
                continue;
            }
            let slot = (encoded as u32 & 0x7fff_ffff) as usize;
            if self.mutable.get(slot).is_some_and(|s| s == field)
                && let Some(axis) = self.axes.iter().position(|&v| v == Some(i))
            {
                return Ok(axis);
            }
        }
        Err(format!("Missing blend input for {field}"))
    }

    /// Bind one copy record and its optional post-copy Boolean negation.
    fn record(
        &self,
        record: &FFields<'_, '_>,
        entries: &FFields<'_, '_>,
        node: &str,
    ) -> Result<FExposedValueCopyRecord, String> {
        let index = record
            .index("CopyIndex")
            .map_err(|e| format!("Copy record index: {e}"))?;
        let copy = self
            .copies
            .get(index)
            .ok_or_else(|| format!("Invalid property access copy {index}"))?;
        let op = record
            .name("PostCopyOperation")
            .map_err(|e| format!("Post-copy operation: {e}"))?;
        let negate = match op.rsplit("::").next() {
            Some("LogicalNegateBool") => true,
            Some("None") => false,
            _ => return Err(format!("Unsupported copy operation {op}")),
        };
        let target = match copy.destination.as_slice() {
            [owner, key]
                if owner == node
                    && key == "bCanEnterTransition"
                    && copy.kind.ends_with("::Bool") =>
            {
                ECopyTarget::Rule
            }
            [owner, key]
                if owner == "__AnimBlueprintMutables"
                    && copy.kind.ends_with("::DemoteDoubleToFloat")
                    && !negate =>
            {
                ECopyTarget::Axis(
                    self.axis(key, entries)
                        .map_err(|e| format!("Blend binding: {e}"))?,
                )
            }
            [key] if copy.kind.ends_with("::Bool") => ECopyTarget::Field(key.clone()),
            path => return Err(format!("Unsupported {} destination {path:?}", copy.kind)),
        };
        let active_only = record
            .flag("bOnlyUpdateWhenActive")
            .map_err(|e| format!("Activity flag: {e}"))?;
        Ok(FExposedValueCopyRecord {
            source: copy.source.clone(),
            target,
            negate,
            active_only,
        })
    }
}

impl FExposedValueHandler {
    /// Link the class default object's sparse animation extension to its generated properties.
    pub(super) fn read(
        pkg: &FPackage,
        generated: &[FPropertyTag<'_>],
        defaults: &[FPropertyTag<'_>],
        tail: &[u8],
        class: &UAnimBlueprintGeneratedClass,
    ) -> Result<Vec<Self>, String> {
        let mut ar = FArchive::new(tail);
        let id = ar
            .i32("constant data")
            .map_err(|e| format!("Sparse data type: {e}"))?;
        let kind = pkg
            .object(id)
            .map_err(|e| format!("Constant data class: {e}"))?;
        if !kind.contains("AnimBlueprintGeneratedConstantData") {
            return Err(format!("Unknown constant data {kind}"));
        }
        let sparse = FPropertyTag::fields(&mut ar, &pkg.names, pkg.summary.ue5)
            .map_err(|e| format!("Sparse defaults: {e}"))?;
        let generated = FFields {
            pkg,
            tags: generated,
        };
        let extension = sparse
            .iter()
            .find(|f| f.name == "AnimBlueprintExtension_PropertyAccess")
            .ok_or("No property access extension")?;
        let mutable = defaults
            .iter()
            .find(|t| t.name == "__AnimBlueprintMutables")
            .ok_or("No mutable structure")?;
        let library = FPropertyAccessLibrary {
            copies: FPropertyAccessLibrary::copies(extension, pkg)
                .map_err(|e| format!("Property access: {e}"))?,
            axes: FPropertyAccessLibrary::axes(&generated)
                .map_err(|e| format!("Blend slots: {e}"))?,
            mutable: fields(mutable, pkg)
                .map_err(|e| format!("Mutable fields: {e}"))?
                .into_iter()
                .map(|t| t.name)
                .collect(),
        };
        let data = generated
            .rows("AnimNodeData", "AnimNodeData")
            .map_err(|e| format!("Folded node data: {e}"))?;
        let mut handlers = Vec::new();
        for (node, name) in class.node_names.iter().enumerate() {
            let Some(tag) = sparse.iter().find(|t| {
                &t.name == name
                    && t.types
                        .get(1)
                        .is_some_and(|s| s == "AnimNodeExposedValueHandler_PropertyAccess")
            }) else {
                continue;
            };
            let tags = fields(tag, pkg).map_err(|e| format!("Handler {name}: {e}"))?;
            let f = FFields { pkg, tags: &tags };
            let function = f
                .name("BoundFunction")
                .map_err(|e| format!("Bound handler: {e}"))?;
            let entries = FFields {
                pkg,
                tags: data.get(node).ok_or("Missing folded node")?,
            };
            let mut copies = Vec::new();
            for row in f
                .rows("CopyRecords", "ExposedValueCopyRecord")
                .map_err(|e| format!("Copies {name}: {e}"))?
            {
                copies.push(
                    library
                        .record(&FFields { pkg, tags: &row }, &entries, name)
                        .map_err(|e| format!("Bind {name}: {e}"))?,
                );
            }
            if function != "None"
                || !copies.is_empty()
                || matches!(class.nodes[node], FAnimGraphNode::Rule)
            {
                handlers.push(Self {
                    node,
                    name: name.clone(),
                    function: (function != "None").then_some(function),
                    copies,
                });
            }
        }
        Ok(handlers)
    }
}
