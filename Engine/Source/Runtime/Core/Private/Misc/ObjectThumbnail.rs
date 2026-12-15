use super::archive::FArchive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EThumbnailPayload {
    Png,
    Jpeg,
    Bgra8,
    Gray8,
}

pub struct FObjectThumbnail {
    pub width: usize,
    pub height: usize,
    pub encoding: EThumbnailPayload,
    pub swap_red_blue: bool,
    pub compressed: Vec<u8>,
}

impl std::fmt::Debug for FObjectThumbnail {
    /// Keep binary image contents out of package diagnostics.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FObjectThumbnail")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("encoding", &self.encoding)
            .field("bytes", &self.compressed.len())
            .finish()
    }
}

impl FObjectThumbnail {
    /// Bound the decoded pixel budget independently of a stacked texture's aspect ratio.
    pub fn supports_extent(width: usize, height: usize) -> bool {
        (1..=16384).contains(&width)
            && (1..=16384).contains(&height)
            && width * height <= 4096 * 4096
    }

    /// Extract the compressed image for a named export from a native thumbnail table.
    pub fn find(header: &[u8], table: usize, name: &str) -> Result<Option<Self>, String> {
        if table == 0 {
            return Ok(None);
        }
        let mut ar = FArchive::new(header);
        ar.seek(table)
            .map_err(|e| format!("Thumbnail table seek failed: {e}"))?;
        let count = ar
            .count("thumbnail count")
            .map_err(|e| format!("Invalid thumbnail table: {e}"))?;
        for i in 0..count {
            ar.string()
                .map_err(|e| format!("Thumbnail {i} class failed: {e}"))?;
            let path = ar
                .string()
                .map_err(|e| format!("Thumbnail {i} path failed: {e}"))?;
            let offset = ar
                .i32("thumbnail offset")
                .map_err(|e| format!("Thumbnail {i} location failed: {e}"))?;
            if path == name && offset > 0 {
                ar.seek(offset as usize)
                    .map_err(|e| format!("Thumbnail {i} data seek failed: {e}"))?;
                return Self::read(&mut ar)
                    .map_err(|e| format!("Thumbnail {i} payload failed: {e}"));
            }
        }
        Ok(None)
    }

    /// Interpret a negative serialized height as a JPEG compression marker.
    fn read(ar: &mut FArchive<'_>) -> Result<Option<Self>, String> {
        let width = ar
            .count("width")
            .map_err(|e| format!("Invalid thumbnail width: {e}"))?;
        let signed = ar
            .i32("height")
            .map_err(|e| format!("Invalid thumbnail height: {e}"))?;
        let height = signed.unsigned_abs() as usize;
        if height == 0 || width == 0 {
            return Ok(None);
        }
        let size = ar
            .count("image bytes")
            .map_err(|e| format!("Invalid compressed size: {e}"))?;
        if size == 0 {
            return Ok(None);
        }
        let compressed = ar
            .take(size)
            .map_err(|e| format!("Invalid thumbnail payload bounds: {e}"))?
            .to_vec();
        Ok(Some(Self {
            width,
            height,
            encoding: if signed < 0 {
                EThumbnailPayload::Jpeg
            } else {
                EThumbnailPayload::Png
            },
            swap_red_blue: false,
            compressed,
        }))
    }
}
