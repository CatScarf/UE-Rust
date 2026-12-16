use mesh_utilities::mesh_distance_field_utilities::{
    FDistanceFieldBuildSettings, FSparseDistanceFieldMip,
};

/// Check the brick address sentinel, cross-brick filtering and nonresident data validation.
pub fn run() -> Result<(), String> {
    let descriptor = FSparseDistanceFieldMip {
        indirection_dimensions: [3, 1, 1],
        num_distance_field_bricks: 2,
        volume_to_virtual_uv_scale: [1. / 3., 0.5, 0.5],
        volume_to_virtual_uv_add: [1. / 3., 0.5, 0.5],
        distance_field_to_volume_scale_bias: [2., -1.],
        ..Default::default()
    };
    let mut stream = Vec::new();
    for i in [0u32, 1, u32::MAX] {
        stream.extend_from_slice(&i.to_le_bytes());
    }
    for base in [0, 7] {
        stream.extend((0..512).map(|i| ((i % 8 + base) * 17) as u8));
    }
    let view = descriptor
        .bind(&stream)
        .map_err(|e| format!("Bind contiguous test bricks: {e}"))?;
    let a = view.sample([-0.001, 0., 0.]);
    let b = view.sample([0.001, 0., 0.]);
    let [x, y, z] = view.gradient([0.; 3]);
    if !(b > a && b - a < 0.003 && x > 0. && y == 0. && z == 0.) || view.sample([1., 0., 0.]) != 1.
    {
        return Err(format!(
            "Sparse field boundary {a}..{b}, gradient [{x},{y},{z}]"
        ));
    }
    stream[0] = 2;
    if descriptor.bind(&stream).is_ok() {
        return Err("Invalid brick offset was accepted".into());
    }
    let settings = FDistanceFieldBuildSettings::default();
    let faces = [[[0., 0., 0.], [0., 1., 0.], [1., 0., 0.]]];
    if settings
        .generate_signed_distance_field_volume_data([[0.; 3], [1.; 3]], &faces, &[], &[false])
        .map_err(|e| format!("Exclude transparent face: {e}"))?
        .is_some()
    {
        return Err("Transparent triangle produced a distance field".into());
    }
    streaming().map_err(|e| format!("Stream sparse volume: {e}"))
}

use mesh_utilities::mesh_distance_field_utilities::FDistanceFieldVolumeData;
use renderer::distance_field_streaming::{
    FDistanceFieldAtlasSettings, FDistanceFieldSceneExtension,
};
use std::sync::Arc;

/// Supply one resident and two streamable mips using the native offset layout.
fn fixture() -> Result<Arc<FDistanceFieldVolumeData>, String> {
    let descriptor = FSparseDistanceFieldMip {
        indirection_dimensions: [1; 3],
        num_distance_field_bricks: 1,
        volume_to_virtual_uv_scale: [0.25; 3],
        volume_to_virtual_uv_add: [0.5; 3],
        distance_field_to_volume_scale_bias: [2., -1.],
        ..Default::default()
    };
    let mut mips = [descriptor; 3];
    let mut payload = vec![0; 516];
    payload[4..].fill(129);
    let mut streamed = Vec::new();
    for m in &mut mips[..2] {
        m.bulk_offset = streamed.len() as u32;
        m.bulk_size = payload.len() as u32;
        streamed.extend_from_slice(&payload);
    }
    FDistanceFieldVolumeData::from_parts([[-1.; 3], [1.; 3]], false, mips, payload, streamed)
        .map(Arc::new)
        .map_err(|e| format!("Prepare three mip field: {e}"))
}

/// Exercise reverse mip ordering, block reuse and stale asynchronous reads after asset replacement.
fn streaming() -> Result<(), String> {
    let mut scene = FDistanceFieldSceneExtension::new(FDistanceFieldAtlasSettings::default())
        .map_err(|e| format!("Create atlas: {e}"))?;
    let source = fixture().map_err(|e| format!("Create field: {e}"))?;
    let id = scene
        .add(Arc::clone(&source))
        .map_err(|e| format!("Register asset: {e}"))?;
    let alias = scene
        .add(source)
        .map_err(|e| format!("Register second instance: {e}"))?;
    if alias != id {
        return Err("Duplicated shared distance field".into());
    }
    scene
        .remove(alias)
        .map_err(|e| format!("Drop second instance: {e}"))?;
    let first = scene
        .update_distance_field_atlas(&[])
        .map_err(|e| format!("Upload coarse field: {e}"))?;
    if first.brick_coordinates != [[0; 4]] || first.assets[0].1[0][0] >> 30 != 1 {
        return Err("Wrong initial field address".into());
    }
    let snapshot = scene.asset_snapshot();
    let mut ring = renderer::distance_field_streaming::FDistanceFieldStreamingReadbacks::default();
    for fence in 1..=5 {
        if ring
            .enqueue(&scene, fence)
            .map_err(|e| format!("Queue field readback: {e}"))?
            != (fence <= 4)
        {
            return Err("Unexpected field readback capacity".into());
        }
    }
    let requests = ring
        .latest(3, |fence| {
            if fence != 3 {
                return Err(format!("Wrong completed fence {fence}"));
            }
            Ok(vec![1, id.index(), 3])
        })
        .map_err(|e| format!("Read field requests: {e}"))?
        .ok_or("Missing field requests")?;
    for expected in [1, 2, 2, 3] {
        let batch = scene
            .update_distance_field_atlas(&requests)
            .map_err(|e| format!("Update field residency: {e}"))?;
        if scene.resident_mips(id) != Some(expected) {
            return Err(format!("Expected {expected} resident mips"));
        }
        for (_, entries) in batch.indirection {
            if entries != [16 * (expected as u32 - 1)] {
                return Err(format!("Incorrect block remap {entries:?}"));
            }
        }
    }
    let drop = FDistanceFieldSceneExtension::decode_requests(&snapshot, &[1, id.index(), 1])
        .map_err(|e| format!("Decode eviction: {e}"))?;
    scene
        .update_distance_field_atlas(&drop)
        .map_err(|e| format!("Retire fine mip: {e}"))?;
    scene
        .update_distance_field_atlas(&requests)
        .map_err(|e| format!("Request replacement: {e}"))?;
    scene
        .remove(id)
        .map_err(|e| format!("Unregister field: {e}"))?;
    let next = scene
        .add(fixture().map_err(|e| format!("Rebuild field: {e}"))?)
        .map_err(|e| format!("Reuse slot: {e}"))?;
    let replaced = scene
        .update_distance_field_atlas(&requests)
        .map_err(|e| format!("Resolve stale request: {e}"))?;
    if next == id
        || next.index() != id.index()
        || replaced.brick_data.len() != 1
        || scene.resident_mips(next) != Some(1)
        || scene.resident_mips(id).is_some()
    {
        return Err("Stale mip update reached a different mesh".into());
    }
    Ok(())
}
