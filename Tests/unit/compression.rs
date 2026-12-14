use core_uobject::editor_bulk::FEditorBulkData;
use ue_core::archive::FArchive;

/// Check a typed editor bulk locator without any fixture packages on disk.
pub fn bulk() {
    let mut payload = Vec::new();
    for header in [0x9e2a83c1u64, 8, 29, 13, 16, 8, 13, 5] {
        payload.extend(header.to_le_bytes());
    }
    payload.extend([
        120, 156, 75, 76, 74, 78, 73, 77, 75, 207, 0, 0, 14, 0, 3, 37, 120, 156, 203, 204, 202,
        206, 201, 5, 0, 6, 64, 2, 24,
    ]);
    let mut header = 3u32.to_le_bytes().to_vec();
    header.extend(13u32.to_le_bytes());
    header.extend((payload.len() as u32).to_le_bytes());
    header.extend(0u64.to_le_bytes());
    let decode = |bytes: &[u8]| {
        core_uobject::bulk::FByteBulkData::read(&mut FArchive::new(&header), bytes, 0, 13)
            .map(std::borrow::Cow::into_owned)
    };
    assert_eq!(decode(&payload), Ok(b"abcdefghijklm".to_vec()));
    payload.pop();
    assert!(decode(&payload).is_err());
    let file = super::mesh::package();
    let mut data = 64i32.to_le_bytes().to_vec();
    data.extend([1; 16]);
    data.extend(&file[28..48]);
    data.extend(64i64.to_le_bytes());
    data.extend(77i64.to_le_bytes());
    for n in 0..data.len() {
        assert!(FEditorBulkData::read(&mut FArchive::new(&data[..n])).is_err());
    }
    let Ok(mut meta) = FEditorBulkData::read(&mut FArchive::new(&data)) else {
        panic!("Valid bulk locator failed")
    };
    let Ok(buffer) = meta.buffer(&file) else {
        panic!("Valid editor buffer failed")
    };
    assert_eq!(buffer.decompress(64), Ok(b"abcdefgh".repeat(8)));
    assert!(meta.buffer(&file[..110]).is_err());
    meta.content_id[3] ^= 1;
    assert!(meta.buffer(&file).is_err());
    meta.offset = usize::MAX;
    assert!(meta.buffer(&file).is_err());
    for flags in [1, 2, 4, 8, 32, 256, 512, 1024] {
        data[..4].copy_from_slice(&i32::to_le_bytes(flags));
        assert!(FEditorBulkData::read(&mut FArchive::new(&data)).is_err());
    }
}

/// Frame one entropy array as an independent compressed block.
fn block(kind: u8, n: usize, payload: &[u8]) -> Vec<u8> {
    let word = (u64::from(kind) << 36) | (((n - 1) as u64) << 18) | payload.len() as u64;
    let mut data = vec![0x8c, 6];
    data.extend(&(payload.len() as u32 + 4).to_be_bytes()[1..]);
    data.extend(&word.to_be_bytes()[3..]);
    data.extend(payload);
    data
}

/// Generate a two-symbol canonical alphabet followed by one or two three-stream groups.
fn alphabet(six: bool) -> Vec<u8> {
    let bits = (2u32 << 22) | (65 << 11) | (66 << 3);
    let mut payload = bits.to_be_bytes().to_vec();
    let group = [1, 0, 0xaa, 0xaa, 0x55];
    if six {
        payload.extend([5, 0, 0]);
        payload.extend(group);
    }
    payload.extend(group);
    payload
}

/// Exercise three- and six-stream decoding, nested RLE and invalid stream boundaries.
pub fn entropy() {
    use oodle_data_compression::decompress;
    for six in [false, true] {
        let payload = alphabet(six);
        let n = if six { 48 } else { 24 };
        let kind = if six { 4 } else { 2 };
        let data = block(kind, n, &payload);
        assert_eq!(decompress(&data, n), Ok(b"AB".repeat(n / 2)));
        for i in 0..payload.len() {
            assert!(decompress(&block(kind, n, &payload[..i]), n).is_err());
        }
        let mut malformed = payload;
        malformed[4] = 255;
        assert!(decompress(&block(kind, n, &malformed), n).is_err());
    }
    let mut nested = block(2, 24, &alphabet(false))[5..].to_vec();
    nested.extend([0x18, 0x1a]);
    let mut expected = b"AB".repeat(12);
    expected.resize(64, 0);
    assert_eq!(decompress(&block(3, 64, &nested), 64), Ok(expected));
    assert_eq!(
        decompress(&block(3, 128, &[0, 37, 0, 9, 1]), 128),
        Ok(vec![37; 128])
    );
    assert_eq!(decompress(&block(3, 50, &[17]), 50), Ok(vec![17; 50]));
    for malformed in [&[0, 1][..], &[0, 9], &[0, 0, 9], &[0, 0xff]] {
        assert!(decompress(&block(3, 16, malformed), 16).is_err());
    }
}

/// Verify leaf coverage, preorder exits and bounds on an uneven split.
pub fn hierarchy() {
    let faces: Vec<_> = (0..53)
        .rev()
        .map(|i| [[i as f32, -1., 0.], [i as f32, 0., 0.], [i as f32, 1., 2.]])
        .collect();
    let tree = geometry_core::TMeshAABBTree3::build(&faces);
    assert_eq!(tree.nodes[0].skip, tree.nodes.len());
    let mut seen = [false; 53];
    let mut cursor = 0;
    for (i, node) in tree.nodes.iter().enumerate() {
        assert!(node.skip > i && node.skip <= tree.nodes.len());
        assert_eq!(tree.nodes[node.skip - 1].end, node.end);
        if node.count == 0 {
            continue;
        }
        assert_eq!(node.skip, i + 1);
        assert_eq!(node.end, cursor + node.count);
        for &j in &tree.triangles[cursor..node.end] {
            assert!(!seen[j]);
            seen[j] = true;
            for p in faces[j] {
                assert!((0..3).all(|a| node.min[a] <= p[a] && p[a] <= node.max[a]));
            }
        }
        cursor = node.end;
    }
    assert!(seen.into_iter().all(|v| v));
    for (origin, direction, first) in [(-2., 2., 52), (54., -2., 0)] {
        let mut tested = 0;
        let hit = tree.find_nearest_hit_triangle(
            [origin, 1., 2.],
            [direction, 0., -0.],
            f32::INFINITY,
            |i| {
                tested += 1;
                Some((faces[i][0][0] - origin) / direction)
            },
        );
        assert_eq!(hit, Some((first, 1.)));
        assert!(tested <= 8);
    }
    for (origin, limit) in [
        ([-1., 2., 0.], 4.),
        ([-1., 0., 0.], 0.5),
        ([54., 0., 0.], 4.),
    ] {
        assert_eq!(
            tree.find_nearest_hit_triangle(origin, [1., 0., 0.], limit, |_| panic!(
                "Pruned leaf visited"
            )),
            None
        );
    }
    let flat = geometry_core::TMeshAABBTree3::build(&[faces[0]; 17]);
    let cast =
        |limit| flat.find_nearest_hit_triangle([51., 0., 0.], [1., 0., 0.], limit, |_| Some(1.));
    assert_eq!(cast(1.), None);
    assert_eq!(cast(2.), Some((0, 1.)));
}
