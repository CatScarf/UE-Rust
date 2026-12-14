use d3d12_rhi::{FD3D12DynamicRHI, FRHICopyTextureInfo, FUpdateTextureRegion2D};

/// Round-trip the default engine material's native source textures through hardware mip views.
pub fn grid(
    device: &mut FD3D12DynamicRHI,
    program: &ue_engine::material_compiler::FMaterialProgram,
) -> Result<(), String> {
    let bindings = program
        .texture_bindings()
        .map_err(|e| format!("Resolve grid bindings: {e}"))?;
    if bindings.is_empty() {
        return Err("Grid has no live textures".into());
    }
    for offset in bindings {
        let texture = program
            .texture_resource(offset)
            .map_err(|e| format!("Decode grid texture at {offset}: {e}"))?;
        let data: Vec<_> = texture.mips.iter().map(Vec::as_slice).collect();
        let src = device
            .create_texture_2d(texture.extent, &data)
            .map_err(|e| format!("Grid source: {e}"))?;
        let blank = vec![0; data[0].len()];
        let zeros: Vec<_> = data.iter().map(|bytes| &blank[..bytes.len()]).collect();
        let mut dst = device
            .create_texture_2d(texture.extent, &zeros)
            .map_err(|e| format!("Grid destination: {e}"))?;
        let mut regions = Vec::new();
        for mip in 0..src.desc().num_mips {
            let size = src
                .desc()
                .mip_extent(mip)
                .map_err(|e| format!("Grid extent: {e}"))?;
            regions.push(FRHICopyTextureInfo {
                source_mip: mip,
                dest_mip: mip,
                ..FRHICopyTextureInfo::full(size)
            });
        }
        device
            .copy_texture_2d(&src, &mut dst, &regions)
            .map_err(|e| format!("Copy grid chain: {e}"))?;
        let mut cursor = offset;
        for region in regions {
            let mip = region.dest_mip;
            let rgba = device
                .read_texture_2d(&dst, mip)
                .map_err(|e| format!("Grid mip {mip}: {e}"))?;
            if rgba.len() != data[mip as usize].len() {
                return Err(format!("Unexpected grid mip size at {mip}"));
            }
            cursor += 1;
            for (i, p) in rgba.as_chunks::<4>().0.iter().enumerate() {
                let bgra = program.textures[cursor + i / 4][i % 4].to_le_bytes();
                if [p[2], p[1], p[0], p[3]] != bgra {
                    return Err(format!("Grid texture {offset} mip {mip} texel {i} failed"));
                }
            }
            cursor += rgba.len().div_ceil(16);
        }
    }
    Ok(())
}

/// Exercise pitched updates and cross-mip SRV/UAV bindings on the real adapter.
pub fn run(device: &mut FD3D12DynamicRHI) -> Result<(), String> {
    let base: Vec<u8> = (0..67 * 19 * 4).map(|i| (i * 37 + 13) as u8).collect();
    let small: Vec<u8> = (0..33 * 9 * 4).map(|i| (i * 19 + 7) as u8).collect();
    let mut src = device
        .create_texture_2d([67, 19], &[&base, &small])
        .map_err(|e| format!("Create source chain: {e}"))?;
    let mut expected = vec![23; 71 * 25 * 4];
    let mut low = vec![41; 35 * 12 * 4];
    let mut dst = device
        .create_texture_2d([71, 25], &[&expected, &low])
        .map_err(|e| format!("Create target chain: {e}"))?;
    let patch = [87u8; 2 * 32 + 20];
    device
        .update_texture_2d(
            &mut src,
            &[FUpdateTextureRegion2D {
                mip: 1,
                dest_position: [5, 3],
                size: [5, 3],
                source_pitch: 32,
                source: &patch,
            }],
        )
        .map_err(|e| format!("Pitched mip update: {e}"))?;
    let regions = [
        FRHICopyTextureInfo {
            source_mip: 1,
            dest_mip: 0,
            source_position: [2, 1],
            dest_position: [39, 17],
            size: [31, 8],
        },
        FRHICopyTextureInfo {
            source_mip: 0,
            dest_mip: 1,
            source_position: [31, 5],
            dest_position: [0, 0],
            size: [35, 12],
        },
    ];
    device
        .copy_texture_2d(&src, &mut dst, &regions)
        .map_err(|e| format!("Copy both mip levels: {e}"))?;
    for y in 0..8 {
        for x in 0..31 {
            let i = ((y + 17) * 71 + x + 39) * 4;
            let j = ((y + 1) * 33 + x + 2) * 4;
            if (3..8).contains(&x) && (2..5).contains(&y) {
                expected[i..i + 4].fill(87);
            } else {
                expected[i..i + 4].copy_from_slice(&small[j..j + 4]);
            }
        }
    }
    for (y, row) in low.as_chunks_mut::<{ 35 * 4 }>().0.iter_mut().enumerate() {
        let j = ((y + 5) * 67 + 31) * 4;
        row.copy_from_slice(&base[j..j + 35 * 4]);
    }
    for (mip, reference) in [(0, expected), (1, low)] {
        let bytes = device
            .read_texture_2d(&dst, mip)
            .map_err(|e| format!("Read copied mip {mip}: {e}"))?;
        if bytes.len() != reference.len() {
            return Err(format!("Invalid mip {mip} length {}", bytes.len()));
        }
        if let Some(i) = bytes.iter().zip(&reference).position(|(a, b)| a != b) {
            return Err(format!(
                "Mip {mip} byte {i}: expected {}, read {}",
                reference[i], bytes[i]
            ));
        }
    }
    Ok(())
}
