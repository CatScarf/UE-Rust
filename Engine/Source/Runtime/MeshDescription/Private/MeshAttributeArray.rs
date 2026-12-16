use ue_core::archive::FArchive;

pub struct Attribute<'a> {
    pub kind: usize,
    pub extent: usize,
    pub extra: Vec<&'a [u8]>,
    pub first: Option<&'a [u8]>,
    pub names: Vec<String>,
}

impl<'a> Attribute<'a> {
    /// Expand the versioned unique-name table and its variable-width indices.
    fn read_names(ar: &mut FArchive<'a>, len: usize, indexed: bool) -> Result<Vec<String>, String> {
        if len == 0 {
            return Ok(Vec::new());
        }
        let distinct = if indexed {
            ar.count("distinct names")
                .map_err(|e| format!("Name table size failed: {e}"))?
        } else {
            len
        };
        if distinct == 0 || distinct > len {
            return Err(format!("Invalid distinct name count {distinct} for {len}"));
        }
        let mut table = Vec::new();
        for i in 0..distinct {
            table.push(
                ar.string()
                    .map_err(|e| format!("Attribute name {i} failed: {e}"))?,
            );
        }
        if distinct == len {
            return Ok(table);
        }
        let width = if distinct == 1 {
            0
        } else {
            match ar
                .take(1)
                .map_err(|e| format!("Missing index width: {e}"))?[0]
            {
                0 => 1,
                1 => 2,
                2 => 4,
                w => return Err(format!("Unknown name index size {w}")),
            }
        };
        let mut names = Vec::new();
        let mut budget = 64usize << 20;
        for i in 0..len {
            let mut bytes = [0; 4];
            bytes[..width].copy_from_slice(
                ar.take(width)
                    .map_err(|e| format!("Name index {i} failed: {e}"))?,
            );
            let index = u32::from_le_bytes(bytes) as usize;
            let name = table
                .get(index)
                .ok_or_else(|| format!("Name index {index} exceeds {distinct}"))?;
            budget = budget
                .checked_sub(name.len() + size_of::<String>())
                .ok_or("Expanded name array exceeds 64 MiB")?;
            names.push(name.clone());
        }
        Ok(names)
    }

    /// Read dense attribute channels using the on-disk type and array extent.
    pub fn read(ar: &mut FArchive<'a>, count: usize, indexed: bool) -> Result<Self, String> {
        Self::decode(ar, count, indexed, false).map_err(|e| format!("Mesh attribute: {e}"))
    }

    /// Older channel blocks store scalar extent implicitly for every attribute.
    pub(super) fn decode(
        ar: &mut FArchive<'a>,
        count: usize,
        indexed: bool,
        legacy: bool,
    ) -> Result<Self, String> {
        let kind = ar
            .count("kind")
            .map_err(|e| format!("Attribute type failed: {e}"))?;
        let extent = if legacy {
            1
        } else {
            ar.count("extent")
                .map_err(|e| format!("Attribute extent failed: {e}"))?
        };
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
        let mut extra = Vec::new();
        let mut names = Vec::new();
        for c in 0..channels {
            let dims = if legacy {
                1
            } else {
                ar.count("dimensions")
                    .map_err(|e| format!("Channel {c} extent failed: {e}"))?
            };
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
                let values = Self::read_names(ar, len, indexed)
                    .map_err(|e| format!("Name channel {c} failed: {e}"))?;
                if c == 0 {
                    names = values;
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
                    first = Some(data)
                } else {
                    extra.push(data)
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
            extra,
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
        self.vector_at(self.first, kind, index)
    }

    /// Expand additional UV channels by vertex instance rather than position.
    pub fn append_uvs(
        &self,
        streams: &mut Vec<Vec<[[f32; 2]; 3]>>,
        indices: [usize; 3],
    ) -> Result<(), String> {
        streams.resize_with(self.extra.len(), Vec::new);
        for (i, (stream, bytes)) in streams.iter_mut().zip(&self.extra).enumerate() {
            let mut triangle = [[0.; 2]; 3];
            for (output, index) in triangle.iter_mut().zip(indices) {
                *output = self
                    .vector_at(Some(bytes), 2, index)
                    .map_err(|e| format!("UV channel {} corner {index}: {e}", i + 1))?;
            }
            stream.push(triangle);
        }
        Ok(())
    }

    /// Pack a linear vertex-instance color into the RGBA stream consumed by the vertex factory.
    pub(super) fn color(&self, index: usize) -> Result<[u8; 4], String> {
        let color = self
            .vector::<4>(0, index)
            .map_err(|e| format!("Vertex instance {index} color: {e}"))?;
        if color == [1.; 4] {
            return Ok([255; 4]);
        }
        let [b, g, r, a] = ue_core::color::FLinearColor(color).to_bgra();
        Ok([r, g, b, a])
    }

    /// Decode one vector at the requested row of a dense channel.
    fn vector_at<const N: usize>(
        &self,
        bytes: Option<&[u8]>,
        kind: usize,
        index: usize,
    ) -> Result<[f32; N], String> {
        if self.kind != kind || self.extent != 1 {
            return Err("Vector channel type mismatch".into());
        }
        let bytes = bytes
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
