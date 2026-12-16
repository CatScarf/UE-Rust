use mesh_description::FMeshDescription;
use ue_core::archive::FArchive;

pub struct FRawMeshBulkData;

impl FRawMeshBulkData {
    /// Advance past a preceding raw source model and its serialized identity.
    pub fn skip<'a>(ar: &mut FArchive<'a>, bytes: &'a [u8], base: usize) -> Result<(), String> {
        core_uobject::bulk::FByteBulkData::read(ar, bytes, base, 256 << 20)
            .map_err(|e| format!("Skip raw mesh data: {e}"))?;
        ar.guid().map_err(|e| format!("Read raw mesh GUID: {e}"))?;
        ar.boolean()
            .map_err(|e| format!("Read raw mesh hash flag: {e}"))?;
        Ok(())
    }
    /// Borrow raw model data directly and inflate compressed source models on demand.
    pub fn read<'a>(
        ar: &mut FArchive<'a>,
        bytes: &'a [u8],
        base: usize,
    ) -> Result<std::borrow::Cow<'a, [u8]>, String> {
        let model = core_uobject::bulk::FByteBulkData::read(ar, bytes, base, 256 << 20)
            .map_err(|e| format!("Raw mesh bulk data: {e}"))?;
        if model.is_empty() {
            return Err("Empty raw source model".into());
        }
        Ok(model)
    }
}

pub struct FRawMesh;
impl FRawMesh {
    /// Read a length-prefixed native array after bounding its size to the payload.
    fn rows<'a, const N: usize>(
        ar: &mut FArchive<'a>,
        field: &str,
    ) -> Result<&'a [[u8; N]], String> {
        let n = ar.count(field).map_err(|e| format!("Count {field}: {e}"))?;
        let bytes = n
            .checked_mul(N)
            .ok_or_else(|| format!("Overflow in {field}"))?;
        let data = ar.take(bytes).map_err(|e| format!("Read {field}: {e}"))?;
        Ok(data.as_chunks::<N>().0)
    }

    /// Preserve finite vertex and wedge data without conflating coincident positions.
    fn vector<const N: usize>(data: &[u8]) -> Result<[f32; N], String> {
        let values = std::array::from_fn(|i| {
            f32::from_le_bytes([
                data[i * 4],
                data[i * 4 + 1],
                data[i * 4 + 2],
                data[i * 4 + 3],
            ])
        });
        if values.iter().any(|x| !x.is_finite()) {
            return Err("Non-finite raw vertex".into());
        }
        Ok(values)
    }

    /// Recover the tangent basis orientation from the three serialized wedge directions.
    fn handedness([x, y, z]: [f32; 3], [a, b, c]: [f32; 3], [u, v, w]: [f32; 3]) -> f32 {
        let det = (y * c - z * b) * u + (z * a - x * c) * v + (x * b - y * a) * w;
        if det < 0. { -1. } else { 1. }
    }

    /// Convert a raw face list into vertex instances, UV seams and polygon groups.
    pub fn description(data: &[u8], materials: Vec<String>) -> Result<FMeshDescription, String> {
        let mut ar = FArchive::new(data);
        let version = ar.i32("version").map_err(|e| format!("Raw version: {e}"))?;
        let licensee = ar
            .i32("licensee")
            .map_err(|e| format!("Raw licensee: {e}"))?;
        if !(0..=1).contains(&version) || licensee != 0 {
            return Err(format!("Unknown RawMesh version {version}/{licensee}"));
        }
        let groups = Self::rows::<4>(&mut ar, "FaceMaterialIndices")
            .map_err(|e| format!("Face slots: {e}"))?;
        let masks = Self::rows::<4>(&mut ar, "FaceSmoothingMasks")
            .map_err(|e| format!("Smoothing: {e}"))?;
        let points =
            Self::rows::<12>(&mut ar, "VertexPositions").map_err(|e| format!("Positions: {e}"))?;
        let indices =
            Self::rows::<4>(&mut ar, "WedgeIndices").map_err(|e| format!("Indices: {e}"))?;
        if groups.len() * 3 != indices.len() || masks.len() != groups.len() || indices.is_empty() {
            return Err("Mismatched raw face arrays".into());
        }
        let mut axes = [&[][..]; 3];
        for (axis, name) in axes
            .iter_mut()
            .zip(["WedgeTangentX", "WedgeTangentY", "WedgeTangentZ"])
        {
            *axis = Self::rows::<12>(&mut ar, name).map_err(|e| format!("Wedge axes: {e}"))?;
            if !axis.is_empty() && axis.len() != indices.len() {
                return Err(format!("Partial {name}"));
            }
        }
        let mut uv = &[][..];
        let mut extra_uvs = Vec::new();
        for channel in 0..8 {
            let coords = Self::rows::<8>(&mut ar, "WedgeTexCoords")
                .map_err(|e| format!("UV {channel}: {e}"))?;
            if !coords.is_empty() && coords.len() != indices.len() {
                return Err(format!("Incomplete UV {channel}"));
            }
            if channel == 0 {
                uv = coords;
            } else if !coords.is_empty() {
                extra_uvs.resize_with(channel, Vec::new);
                let stream = &mut extra_uvs[channel - 1];
                stream.reserve(groups.len());
                for (face, values) in coords.as_chunks::<3>().0.iter().enumerate() {
                    let mut triangle = [[0.; 2]; 3];
                    for (corner, bytes) in triangle.iter_mut().zip(values) {
                        *corner = Self::vector(bytes)
                            .map_err(|e| format!("Raw UV {channel} face {face}: {e}"))?;
                    }
                    stream.push(triangle);
                }
            }
        }
        let colors = Self::rows::<4>(&mut ar, "WedgeColors").map_err(|e| format!("Colors: {e}"))?;
        if !colors.is_empty() && colors.len() != indices.len() {
            return Err("Partial wedge color data".into());
        }
        if version == 1 {
            Self::rows::<4>(&mut ar, "MaterialIndexToImportIndex")
                .map_err(|e| format!("Material remap: {e}"))?;
        }
        if ar.position != data.len() {
            return Err(format!("Unconsumed raw data at {}", ar.position));
        }
        let mut out = FMeshDescription {
            materials,
            extra_uvs,
            ..Default::default()
        };
        for point in points {
            out.positions
                .push(Self::vector(point).map_err(|e| format!("Raw position: {e}"))?);
        }
        let basis = axes.iter().all(|channel| !channel.is_empty());
        for (i, face) in indices.as_chunks::<3>().0.iter().enumerate() {
            let corners = face.map(|v| u32::from_le_bytes(v) as usize);
            let group = u32::from_le_bytes(groups[i]) as usize;
            if group >= out.materials.len().max(1) || corners.iter().any(|&v| v >= points.len()) {
                return Err(format!("Invalid raw face {i}"));
            }
            if !colors.is_empty() {
                // Raw FColor wedges are already sRGB, with BGRA bytes on little-endian archives.
                let rgba = std::array::from_fn(|j| {
                    let [b, g, r, a] = colors[3 * i + j];
                    [r, g, b, a]
                });
                FMeshDescription::append_colors(&mut out.colors, i, rgba);
            }
            out.polygon_groups.push(group);
            out.triangles.push(corners);
            let mut normals = [[0.; 3]; 3];
            let mut tangents = [[0.; 4]; 3];
            let mut coords = [[0.; 2]; 3];
            for j in 0..3 {
                let k = i * 3 + j;
                if !axes[2].is_empty() {
                    normals[j] =
                        Self::vector(&axes[2][k]).map_err(|e| format!("Normal {k}: {e}"))?;
                }
                if basis {
                    let x = Self::vector(&axes[0][k]).map_err(|e| format!("Tangent {k}: {e}"))?;
                    let y = Self::vector(&axes[1][k]).map_err(|e| format!("Binormal {k}: {e}"))?;
                    tangents[j] = [x[0], x[1], x[2], Self::handedness(x, y, normals[j])];
                }
                if !uv.is_empty() {
                    coords[j] = Self::vector(&uv[k]).map_err(|e| format!("UV value {k}: {e}"))?;
                }
            }
            if !axes[2].is_empty() {
                out.normals.push(normals);
            }
            if basis {
                out.tangents.push(tangents);
            }
            if !uv.is_empty() {
                out.uv0.push(coords);
            }
        }
        Ok(out)
    }
}
