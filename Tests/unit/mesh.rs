use core_uobject::trailer::FPackageTrailer;
use ue_core::compressed::FCompressedBuffer;
use ue_engine::mesh::FMeshDescription;

/// Construct an independent match packet and a local package trailer.
pub(super) fn package() -> Vec<u8> {
    let seed = b"abcdefgh";
    let raw = seed.repeat(8);
    let hash = blake3::hash(&raw);
    let mut stream = vec![0x8c, 6, 0, 0, 25, 0x88, 0, 23];
    stream.extend(seed);
    stream.extend([0, 0, 0, 0, 0, 1, 60, 0, 0, 0, 0, 0, 1, 39, 128]);
    let size = 68 + stream.len() as u64;
    let mut buffer = vec![0xb7, 0x75, 0x63, 0x62, 0, 0, 0, 0, 3, 3, 3, 18, 0, 0, 0, 1];
    buffer.extend(64u64.to_be_bytes());
    buffer.extend(size.to_be_bytes());
    buffer.extend(hash.as_bytes());
    buffer.extend((stream.len() as u32).to_be_bytes());
    let crc = FCompressedBuffer::header_crc(&buffer[8..]);
    buffer[4..8].copy_from_slice(&crc.to_be_bytes());
    buffer.extend(stream);
    let mut bytes = 0xd1c43b2e80a5f697u64.to_le_bytes().to_vec();
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(77u32.to_le_bytes());
    bytes.extend(size.to_le_bytes());
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(&hash.as_bytes()[..20]);
    bytes.extend(0u64.to_le_bytes());
    bytes.extend(size.to_le_bytes());
    bytes.extend(64u64.to_le_bytes());
    bytes.extend([0; 5]);
    bytes.extend(buffer);
    bytes.extend(0x29bfca045138de76u64.to_le_bytes());
    bytes.extend((size + 97).to_le_bytes());
    bytes.extend(0x9e2a83c1u32.to_le_bytes());
    bytes
}

/// Exercise shared access, per-payload access and filtered trailer entries with the same bytes.
fn trailer_versions(file: &[u8]) {
    use core_uobject::trailer::EPayloadAccessMode;
    for version in 0u32..=2 {
        let mut bytes = file[..24].to_vec();
        bytes[8..12].copy_from_slice(&version.to_le_bytes());
        if version == 0 {
            bytes.push(0);
        }
        bytes.extend(2u32.to_le_bytes());
        bytes.extend([9; 20]);
        bytes.extend(u64::MAX.to_le_bytes());
        bytes.extend(u64::MAX.to_le_bytes());
        bytes.extend(128u64.to_le_bytes());
        if version == 2 {
            bytes.extend([0; 4]);
        }
        if version != 0 {
            bytes.push(2);
        }
        bytes.extend(&file[28..72]);
        if version == 2 {
            bytes.extend([0, 0, 16, 0]);
        }
        if version != 0 {
            bytes.push(0);
        }
        let head = bytes.len() as u32;
        bytes[12..16].copy_from_slice(&head.to_le_bytes());
        bytes.extend(&file[77..]);
        let len = bytes.len();
        bytes[len - 12..len - 4].copy_from_slice(&(len as u64).to_le_bytes());
        let Ok(Some(table)) = FPackageTrailer::lookup(&bytes) else {
            panic!("Invalid version {version} table");
        };
        assert_eq!(
            table.entries[0].access_mode,
            EPayloadAccessMode::Virtualized
        );
        assert_eq!(
            table.entries[1].filter_flags,
            if version == 2 { 16 } else { 0 }
        );
        assert!(table.load_local_payload(&[9; 20]).is_err());
        let Ok(source) = table.load_local_payload(&table.entries[1].identifier) else {
            panic!("Missing local LOD payload");
        };
        assert_eq!(source.decompress(64), Ok(b"abcdefgh".repeat(8)));
    }
}

/// Check the CRC independently, enforce the output cap and detect malformed packet data.
pub fn compressed() {
    assert_eq!(FCompressedBuffer::header_crc(b"123456789"), 0xcbf43926);
    let mut file = package();
    trailer_versions(&file);
    let Ok(entries) = FPackageTrailer::local_payloads(&file) else {
        panic!("Valid trailer rejected")
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].decompress(64), Ok(b"abcdefgh".repeat(8)));
    assert!(entries[0].decompress(63).is_err());
    for cut in [8, 27, 76, 100, file.len() - 1] {
        assert!(FPackageTrailer::local_payloads(&file[..cut]).is_err());
    }
    for i in [28, 48, 56, 64, 76, 81, 143] {
        file[i] ^= 8;
        assert!(FPackageTrailer::local_payloads(&file).is_err());
        file[i] ^= 8;
    }
    for i in [145, 153, 168] {
        file[i] ^= 1;
        let Ok(list) = FPackageTrailer::local_payloads(&file) else {
            panic!("Payload edit affected header")
        };
        assert!(list[0].decompress(64).is_err());
        file[i] ^= 1;
    }
}

/// Serialize test keys using the persistent string proxy representation.
fn key(data: &mut Vec<u8>, name: &str) {
    data.extend((name.len() as i32 + 1).to_le_bytes());
    data.extend(name.as_bytes());
    data.push(0);
}

/// Write a compact occupied element channel with a single attribute.
fn channel(
    data: &mut Vec<u8>,
    group: &str,
    field: &str,
    n: u32,
    kind: u32,
    extent: u32,
    values: &[u32],
) {
    key(data, group);
    let stride = if kind == 1 { 12 } else { 4 };
    key_fields(data, &[1, n, (1 << n) - 1, 0, n, 1]);
    key(data, field);
    key_fields(data, &[kind, extent, n, 1, extent, stride, n * extent]);
    key_fields(data, values);
    data.resize(data.len() + stride as usize + 4, 0);
}

/// Append scalar words to the test archive.
fn key_fields(data: &mut Vec<u8>, values: &[u32]) {
    for &v in values {
        data.extend(v.to_le_bytes());
    }
}

/// Validate corner remapping and reject an out-of-range instance ID.
pub fn description() {
    let mut data = 4u32.to_le_bytes().to_vec();
    channel(
        &mut data,
        "Vertices",
        "Position ",
        3,
        1,
        1,
        &[0, 0, 0, 1f32.to_bits(), 0, 0, 0, 1f32.to_bits(), 0],
    );
    let instance_start = data.len();
    channel(
        &mut data,
        "VertexInstances",
        "VertexIndex",
        3,
        4,
        1,
        &[1, 2, 0],
    );
    let count_offset = instance_start + 4 + "VertexInstances".len() + 1 + 5 * 4;
    data[count_offset] = 3;
    key(&mut data, "Color");
    key_fields(&mut data, &[0, 1, 3, 1, 1, 16, 3]);
    for value in [1f32, 0., 0., 1., 0., 0.5, 1., 0.5, 1., 1., 1., 1.] {
        data.extend(value.to_le_bytes());
    }
    data.extend([0; 20]);
    key(&mut data, "Normal");
    key_fields(&mut data, &[1, 1, 3, 1, 1, 12, 3]);
    for f in [1_f32, 0., 0., 1., 1., 0., 0., 0., 1.] {
        data.extend(f.to_le_bytes());
    }
    data.extend([0; 16]);
    let triangle_start = data.len();
    channel(
        &mut data,
        "Triangles",
        "VertexInstanceIndex",
        1,
        4,
        3,
        &[1, 0, 2],
    );
    let corner = data.len() - 12;
    data[triangle_start + 4 + "Triangles".len() + 1 + 5 * 4] = 2;
    key(&mut data, "PolygonGroupIndex");
    key_fields(&mut data, &[4, 1, 1, 1, 1, 4, 1, 1, 0, 0]);
    let mut modern = data.clone();
    key(&mut data, "PolygonGroups");
    key_fields(&mut data, &[1, 2, 3, 0, 2, 0]);
    let Ok(mesh) = FMeshDescription::read(&data, None) else {
        panic!("Triangle rejected")
    };
    assert_eq!(mesh.triangles, [[2, 1, 0]]);
    assert_eq!(mesh.positions[2], [0., 1., 0.]);
    assert_eq!(mesh.normals, [[[1., 1., 0.], [1., 0., 0.], [0., 0., 1.]]]);
    use ue_core::transform::{FQuat, FTransform};
    let pose = FTransform {
        translation: [0.; 3],
        rotation: FQuat::from_rotator([0.; 3]),
        scale: [2., 1., 1.],
    };
    let Ok(mut instance) =
        ue_engine::mesh::FStaticMeshInstance::source("Triangle".into(), &mesh, pose)
    else {
        panic!("Invalid normal transform")
    };
    assert_eq!(
        instance.vertex_colors(0),
        [[0, 188, 255, 128], [255, 0, 0, 255], [255; 4]]
    );
    let n = instance.normals()[0][0];
    assert!((n[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
    assert_eq!(n[1], n[0]);
    let packed = instance.ray_tracing_geometry().bytes().to_vec();
    assert_eq!(packed.len(), instance.ray_tracing_layout().0 * 16);
    assert!(std::ptr::eq(
        instance.ray_tracing_geometry(),
        instance.ray_tracing_geometry()
    ));
    let reflected = FTransform {
        scale: [-3., 2., 1.],
        ..pose
    };
    assert!(instance.transform(pose, reflected).is_ok());
    assert_ne!(instance.ray_tracing_geometry().bytes(), packed);
    assert_eq!(instance.normals()[0][0], [-n[0], n[1], 0.]);
    assert_eq!(instance.normals()[0][1], [-1., 0., 0.]);
    assert!(instance.transform(reflected, pose).is_ok());
    assert_eq!(instance.normals()[0][0], n);
    assert_eq!(instance.ray_tracing_geometry().bytes(), packed);
    assert_eq!(mesh.polygon_groups, [1]);
    key(&mut modern, "PolygonGroups");
    key_fields(&mut modern, &[1, 3, 7, 0, 3, 1]);
    key(&mut modern, "ImportedMaterialSlotName");
    key_fields(&mut modern, &[6, 1, 3, 1, 1, 3, 2]);
    key(&mut modern, "Stone");
    key(&mut modern, "Metal");
    modern.extend([0, 1, 0, 1]);
    let bad = modern.len() - 1;
    key(&mut modern, "None");
    key_fields(&mut modern, &[0]);
    let Ok(decoded) = FMeshDescription::read(&modern, Some(257)) else {
        panic!("Indexed material names rejected")
    };
    assert_eq!(decoded.materials, ["Metal", "Stone", "Metal"]);
    assert!(FMeshDescription::read(&modern, Some(256)).is_err());
    modern[bad] = 2;
    assert!(FMeshDescription::read(&modern, Some(257)).is_err());
    let n = data.len();
    data[corner] = 3;
    assert!(FMeshDescription::read(&data, None).is_err());
    assert!(FMeshDescription::read(&data[..n - 13], None).is_err());
}
