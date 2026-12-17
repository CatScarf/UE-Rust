use crate::{
    package::FPackage, property::FPropertyTag, resource::FObjectExport, trailer::FPackageTrailer,
};
use ue_core::{archive::FArchive, compressed::FCompressedBuffer};

pub struct FEditorBulkData {
    pub offset: usize,
    pub raw_size: usize,
    pub content_id: [u8; 20],
}

impl FEditorBulkData {
    /// Decode one non-virtualized payload locator from a versioned editor export.
    pub fn read(ar: &mut FArchive<'_>) -> Result<Self, String> {
        Self::read_location(ar, false).map_err(|e| format!("Bulk record: {e}"))
    }

    /// Trailer-backed records omit the inline payload offset.
    fn read_location(ar: &mut FArchive<'_>, allow_trailer: bool) -> Result<Self, String> {
        let flags = ar
            .i32("bulk flags")
            .map_err(|e| format!("Missing storage flags: {e}"))?;
        if flags & !(if allow_trailer { 0x250 } else { 0x50 }) != 0 {
            return Err(format!("Unsupported editor bulk flags {flags:#x}"));
        }
        let id = ar.guid().map_err(|e| format!("Bulk data ID failed: {e}"))?;
        let content_id = ar
            .take(20)
            .map_err(|e| format!("Content ID truncated: {e}"))?
            .try_into()
            .map_err(|e| format!("Content ID size failed: {e}"))?;
        let field = |ar: &mut FArchive<'_>| -> Result<usize, String> {
            let bytes = ar.take(8).map_err(|e| format!("Truncated field: {e}"))?;
            let value = i64::from_le_bytes(
                bytes
                    .try_into()
                    .map_err(|e| format!("Invalid field size: {e}"))?,
            );
            usize::try_from(value).map_err(|e| format!("Invalid bulk location {value}: {e}"))
        };
        let raw_size = field(ar).map_err(|e| format!("Editor payload size failed: {e}"))?;
        let offset = if flags & 0x200 == 0 {
            field(ar).map_err(|e| format!("Editor payload offset failed: {e}"))?
        } else {
            usize::MAX
        };
        if raw_size > 0 && (id == [0; 4] || content_id == [0; 20]) {
            return Err("Missing nonempty payload identity".into());
        }
        Ok(Self {
            offset,
            raw_size,
            content_id,
        })
    }

    /// Check the compressed range and content identity against the export metadata.
    pub fn buffer<'a>(&self, body: &'a [u8]) -> Result<FCompressedBuffer<'a>, String> {
        let tail = body.get(self.offset..).ok_or("Offset exceeds package")?;
        let size = tail.get(24..32).ok_or("Missing compressed size")?;
        let n = u64::from_be_bytes(
            size.try_into()
                .map_err(|e| format!("Invalid compressed size: {e}"))?,
        );
        let stored = usize::try_from(n).map_err(|e| format!("Compressed size overflow: {e}"))?;
        let bytes = tail
            .get(..stored)
            .ok_or("Compressed data exceeds package")?;
        let buffer =
            FCompressedBuffer::read(bytes).map_err(|e| format!("Editor buffer failed: {e}"))?;
        if buffer.raw_size != self.raw_size
            || (self.raw_size > 0 && buffer.hash[..20] != self.content_id)
        {
            return Err("Editor payload identity mismatch".into());
        }
        Ok(buffer)
    }

    /// Locate the editor record after UObject tags and class-specific strip flags.
    fn export(
        bytes: &[u8],
        package: &FPackage,
        item: &FObjectExport,
        texture: bool,
    ) -> Result<Self, String> {
        let end = item
            .offset
            .checked_add(item.size)
            .ok_or("Export range overflow")?;
        let data = bytes
            .get(item.offset as usize..end as usize)
            .ok_or("Missing editor export")?;
        let mut ar = FArchive::new(data);
        if package.summary.ue5 >= 1010 && !item.script.is_empty() {
            let end =
                usize::try_from(item.script.end).map_err(|e| format!("Script boundary: {e}"))?;
            ar.take(end)
                .map_err(|e| format!("Editor property range: {e}"))?;
        } else {
            FPropertyTag::fields(&mut ar, &package.names, package.summary.property_version())
                .map_err(|e| format!("Property prefix failed: {e}"))?;
        }
        if ar.boolean().map_err(|e| format!("GUID flag failed: {e}"))? {
            ar.guid().map_err(|e| format!("Object GUID failed: {e}"))?;
        }
        if texture
            && ar
                .take(2)
                .map_err(|e| format!("Texture strip flags failed: {e}"))?[0]
                & 1
                != 0
        {
            return Err("Texture source data stripped".into());
        }
        let meta =
            Self::read_location(&mut ar, true).map_err(|e| format!("Editor record failed: {e}"))?;
        if !texture {
            ar.guid().map_err(|e| format!("Mesh GUID failed: {e}"))?;
            ar.boolean()
                .map_err(|e| format!("Mesh hash flag failed: {e}"))?;
            if ar.position != data.len() {
                return Err("Unexpected trailing mesh metadata".into());
            }
        }
        Ok(meta)
    }

    /// Resolve one per-LOD mesh wrapper by identity, retaining offsets for pre-trailer versions.
    pub fn mesh_payload<'a>(
        bytes: &'a [u8],
        package: &FPackage,
        item: &FObjectExport,
    ) -> Result<Option<FCompressedBuffer<'a>>, String> {
        let class = package
            .object(item.class)
            .map_err(|e| format!("Read mesh wrapper class: {e}"))?;
        if class != "StaticMeshDescriptionBulkData" {
            return Err(format!("Expected a mesh description instead of {class}"));
        }
        let meta = Self::export(bytes, package, item, false)
            .map_err(|e| format!("Mesh metadata {}: {e}", item.name))?;
        if meta.raw_size == 0 {
            return Ok(None);
        }
        let buffer = if let Some(table) =
            FPackageTrailer::lookup(bytes).map_err(|e| format!("Mesh trailer: {e}"))?
        {
            table
                .load_local_payload(&meta.content_id)
                .map_err(|e| format!("Mesh payload {}: {e}", item.name))?
        } else {
            if meta.offset
                < Self::payload_start(package).map_err(|e| format!("Mesh exports: {e}"))?
            {
                return Err(format!("{} payload overlaps exports", item.name));
            }
            let body = bytes
                .strip_suffix(&0x9e2a83c1u32.to_le_bytes())
                .ok_or("No package end marker")?;
            meta.buffer(body)
                .map_err(|e| format!("Legacy mesh description {}: {e}", item.name))?
        };
        if meta.raw_size != buffer.raw_size {
            return Err(format!("Mesh payload size mismatch for {}", item.name));
        }
        Ok(Some(buffer))
    }

    /// Find the first legal byte for a legacy out-of-line payload.
    fn payload_start(package: &FPackage) -> Result<usize, String> {
        let mut first = package.summary.header;
        for item in &package.exports {
            let end = item
                .offset
                .checked_add(item.size)
                .ok_or("Export end overflow")?;
            first = first.max(usize::try_from(end).map_err(|e| format!("Export end failed: {e}"))?);
        }
        Ok(first)
    }

    /// Select a texture by its serialized content identifier when several pages share a package.
    pub fn texture_payload<'a>(
        bytes: &'a [u8],
        package: &FPackage,
        item: &FObjectExport,
    ) -> Result<FCompressedBuffer<'a>, String> {
        let mut sources =
            Self::local_payloads(bytes, package).map_err(|e| format!("Texture payloads: {e}"))?;
        if sources.len() == 1
            && package
                .exports
                .iter()
                .filter(|e| {
                    matches!(
                        package.object(e.class),
                        Ok("Texture2D" | "TextureCube" | "TextureLightProfile")
                    )
                })
                .take(2)
                .count()
                == 1
        {
            return sources.pop().ok_or_else(|| "Missing texture data".into());
        }
        let metadata = Self::export(bytes, package, item, true)
            .map_err(|e| format!("Page {} metadata: {e}", item.name))?;
        sources
            .into_iter()
            .find(|s| s.hash[..20] == metadata.content_id && s.raw_size == metadata.raw_size)
            .ok_or_else(|| format!("No matching local payload for {}", item.name))
    }

    /// Use the trailer when present and resolve older in-package sources through their exports.
    pub fn local_payloads<'a>(
        bytes: &'a [u8],
        package: &FPackage,
    ) -> Result<Vec<FCompressedBuffer<'a>>, String> {
        if FPackageTrailer::read(bytes)
            .map_err(|e| format!("Package footer failed: {e}"))?
            .is_some()
        {
            return FPackageTrailer::local_payloads(bytes)
                .map_err(|e| format!("Trailer lookup failed: {e}"));
        }
        if !(1004..1010).contains(&package.summary.ue5) || package.summary.flags & 0x2000 != 0 {
            return Err(format!(
                "Unsupported package without trailer at version {}",
                package.summary.ue5
            ));
        }
        let body = &bytes[..bytes.len() - 4];
        let first =
            Self::payload_start(package).map_err(|e| format!("Find editor payload range: {e}"))?;
        let mut result = Vec::new();
        for item in &package.exports {
            let class = package
                .object(item.class)
                .map_err(|e| format!("Bulk class lookup failed: {e}"))?;
            let texture = match class {
                "Texture2D" | "TextureCube" | "TextureLightProfile" => true,
                "StaticMeshDescriptionBulkData" => false,
                _ => continue,
            };
            let meta = Self::export(body, package, item, texture)
                .map_err(|e| format!("{} metadata failed: {e}", item.name))?;
            if meta.offset < first {
                return Err(format!("{} payload overlaps exports", item.name));
            }
            let buffer = meta
                .buffer(body)
                .map_err(|e| format!("{} data failed: {e}", item.name))?;
            if meta.raw_size > 0 {
                result.push(buffer);
            }
        }
        Ok(result)
    }
}
