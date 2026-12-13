use ue_core::archive::FArchive;

pub struct Attribute<'a> {
    pub kind: usize,
    pub extent: usize,
    pub first: Option<&'a [u8]>,
    pub names: Vec<String>,
}

impl<'a> Attribute<'a> {
    /// Read dense attribute channels using the on-disk type and array extent.
    pub fn read(ar: &mut FArchive<'a>, count: usize) -> Result<Self, String> {
        let kind = ar
            .count("kind")
            .map_err(|e| format!("Attribute type failed: {e}"))?;
        let extent = ar
            .count("extent")
            .map_err(|e| format!("Attribute extent failed: {e}"))?;
        let n = ar
            .count("rows")
            .map_err(|e| format!("Attribute rows failed: {e}"))?;
        let channels = ar
            .count("channels")
            .map_err(|e| format!("Attribute channels failed: {e}"))?;
        let width = *[16, 12, 8, 4, 4, 1, 0]
            .get(kind)
            .ok_or_else(|| format!("Unsupported attribute type {kind}"))?;
        if extent == 0 || extent > 64 || channels > 64 || count != n {
            return Err(format!(
                "Unsupported attribute shape {n} x {extent} x {channels} for {count} rows"
            ));
        }
        let mut first = None;
        let mut names = Vec::new();
        for c in 0..channels {
            let dims = ar
                .count("dimensions")
                .map_err(|e| format!("Channel {c} extent failed: {e}"))?;
            if dims != extent {
                return Err("Inconsistent attribute extent".into());
            }
            if kind == 6 {
                let len = ar
                    .count("names")
                    .map_err(|e| format!("Name array failed: {e}"))?;
                if len != n * extent {
                    return Err("Name array size mismatch".into());
                }
                for _ in 0..len {
                    let name = ar
                        .string()
                        .map_err(|e| format!("Attribute name failed: {e}"))?;
                    if c == 0 {
                        names.push(name);
                    }
                }
            } else {
                let stride = ar
                    .count("stride")
                    .map_err(|e| format!("Channel {c} stride failed: {e}"))?;
                let len = ar
                    .count("length")
                    .map_err(|e| format!("Channel {c} length failed: {e}"))?;
                if stride != width || len != n * extent {
                    return Err(format!(
                        "Unexpected channel {c} stride {stride} or length {len}"
                    ));
                }
                let data = ar
                    .take(width * len)
                    .map_err(|e| format!("Attribute values failed: {e}"))?;
                if c == 0 {
                    first = Some(data);
                }
            }
        }
        if kind == 6 {
            ar.string()
                .map_err(|e| format!("Name default failed: {e}"))?;
        } else {
            ar.take(width.max(4))
                .map_err(|e| format!("Attribute default failed: {e}"))?;
        }
        ar.take(4)
            .map_err(|e| format!("Attribute flags failed: {e}"))?;
        Ok(Self {
            kind,
            extent,
            first,
            names,
        })
    }

    /// Resolve a fixed-size attribute record from channel zero.
    pub fn row<const N: usize>(
        &self,
        kind: usize,
        extent: usize,
        index: usize,
    ) -> Result<[u8; N], String> {
        if self.kind != kind || self.extent != extent {
            return Err("Attribute type or extent mismatch".into());
        }
        self.first
            .and_then(|b| b.as_chunks::<N>().0.get(index))
            .copied()
            .ok_or_else(|| format!("Missing channel zero at row {index}"))
    }

    /// Decode a finite vector from the first floating point channel.
    pub fn vector<const N: usize>(&self, kind: usize, index: usize) -> Result<[f32; N], String> {
        if self.kind != kind || self.extent != 1 {
            return Err("Vector channel type mismatch".into());
        }
        let bytes = self
            .first
            .and_then(|b| b.chunks_exact(4 * N).nth(index))
            .ok_or_else(|| format!("Missing vector {index}"))?;
        let v = std::array::from_fn(|i| {
            f32::from_le_bytes([
                bytes[i * 4],
                bytes[i * 4 + 1],
                bytes[i * 4 + 2],
                bytes[i * 4 + 3],
            ])
        });
        if !v.iter().all(|x| x.is_finite()) {
            return Err(format!("Non-finite vector {index}"));
        }
        Ok(v)
    }
}
