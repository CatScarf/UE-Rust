use render_core::FShaderParameters;
use std::time::Instant;
use ue_engine::material_compiler::FMaterialProgram;

/// Measure linear mip filtering and steady-state scene packing separately from GPU setup.
pub(super) fn measure() -> Result<(), String> {
    let width = 512;
    let height = 256;
    let pixels: Vec<_> = (0..width * height)
        .map(|index| {
            let x = (index % width) as u8;
            let y = (index / width) as u8;
            [x ^ y, y, x, 255]
        })
        .collect();
    let mut program = FMaterialProgram::default();
    let start = Instant::now();
    let offset = program
        .append_texture(width, height, &pixels, false)
        .map_err(|e| format!("Build benchmark mips: {e}"))?;
    let build = start.elapsed();
    let texture = program
        .texture_resource(offset)
        .map_err(|e| format!("Resolve benchmark mips: {e}"))?;
    let Some(last) = texture.mips.last() else {
        return Err("Empty mip chain".into());
    };
    if texture.mips.len() != 10 || last != &[128, 128, 128, 255] {
        return Err(format!("Invalid terminal mip {last:?}"));
    }
    let mut data = FShaderParameters::default();
    let mut samples = Vec::with_capacity(10);
    for _ in 0..10 {
        data.reset();
        let start = Instant::now();
        data.append_vectors(std::hint::black_box(&program.textures));
        std::hint::black_box(data.bytes());
        samples.push(start.elapsed());
    }
    samples.remove(0);
    samples.sort_unstable();
    let bytes = data.bytes();
    if bytes.len() != program.textures.len() * 16 || bytes.get(16..20) != Some(pixels[0].as_slice())
    {
        return Err("Corrupt packed material upload".into());
    }
    eprintln!(
        "Material texture {} bytes, mip build {build:?}, median upload {:?}",
        bytes.len(),
        samples[4]
    );
    Ok(())
}
