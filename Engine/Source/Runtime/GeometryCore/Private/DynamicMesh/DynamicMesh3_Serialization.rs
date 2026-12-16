use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_edits::FDynamicMeshEdits;
use crate::index_util::FIndex3i;

/// Compact little-endian binary serializer for FDynamicMesh3 matching UE 6 DynamicMesh3_Serialization.cpp.
pub struct FDynamicMeshSerialization;

impl FDynamicMeshSerialization {
    const MAGIC: [u8; 4] = *b"DM3R";
    const VERSION: u32 = 1;

    /// Serialize `mesh` (compacted) into a little-endian byte buffer.
    pub fn serialize(mesh: &FDynamicMesh3) -> Vec<u8> {
        let (compact, _, _) = FDynamicMeshEdits::compact_copy(mesh);
        let mut buf =
            Vec::with_capacity(16 + compact.vertices.len() * 24 + compact.triangles.len() * 12);
        buf.extend_from_slice(&Self::MAGIC);
        buf.extend_from_slice(&Self::VERSION.to_le_bytes());
        buf.extend_from_slice(&(compact.vertices.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(compact.triangles.len() as u32).to_le_bytes());
        for v in &compact.vertices {
            for &coord in v {
                buf.extend_from_slice(&coord.to_le_bytes());
            }
        }
        for t in &compact.triangles {
            buf.extend_from_slice(&t.a.to_le_bytes());
            buf.extend_from_slice(&t.b.to_le_bytes());
            buf.extend_from_slice(&t.c.to_le_bytes());
        }
        buf
    }

    /// Deserialize a compact FDynamicMesh3 from `bytes`.
    pub fn deserialize(bytes: &[u8]) -> Result<FDynamicMesh3, String> {
        if bytes.len() < 16 || bytes[0..4] != Self::MAGIC {
            return Err("Invalid FDynamicMesh3 header".to_string());
        }
        let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if version != Self::VERSION {
            return Err(format!("Unsupported FDynamicMesh3 version {version}"));
        }
        let num_v = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let num_t = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        let expected = 16 + num_v * 24 + num_t * 12;
        if bytes.len() < expected {
            return Err("Truncated FDynamicMesh3 payload".to_string());
        }
        let mut mesh = FDynamicMesh3::default();
        let mut cursor = 16usize;
        for _ in 0..num_v {
            let x = read_f64(bytes, &mut cursor);
            let y = read_f64(bytes, &mut cursor);
            let z = read_f64(bytes, &mut cursor);
            mesh.append_vertex([x, y, z]);
        }
        for _ in 0..num_t {
            let a = read_i32(bytes, &mut cursor);
            let b = read_i32(bytes, &mut cursor);
            let c = read_i32(bytes, &mut cursor);
            mesh.append_triangle(FIndex3i::new(a, b, c), 0);
        }
        Ok(mesh)
    }
}

/// Read an `f64` from `bytes` at `cursor` and advance by 8.
fn read_f64(bytes: &[u8], cursor: &mut usize) -> f64 {
    let slice = &bytes[*cursor..(*cursor + 8)];
    *cursor += 8;
    f64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ])
}

/// Read an `i32` from `bytes` at `cursor` and advance by 4.
fn read_i32(bytes: &[u8], cursor: &mut usize) -> i32 {
    let slice = &bytes[*cursor..(*cursor + 4)];
    *cursor += 4;
    i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]])
}
