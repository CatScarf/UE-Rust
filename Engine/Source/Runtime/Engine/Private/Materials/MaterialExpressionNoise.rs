use crate::materials::FMaterialParameterValue as Value;
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::archive::FArchive;

#[derive(Clone, PartialEq)]
pub struct FNoiseExpression {
    pub scale: f32,
    pub quality: i32,
    pub noise_function: u8,
    pub turbulence: bool,
    pub levels: i32,
    pub output_min: f32,
    pub output_max: f32,
    pub level_scale: f32,
    pub tiling: bool,
    pub repeat_size: u32,
}

const NOISE_HLSL_HELPERS: &str = r#"uint3 NoiseRand3DPCG16(int3 p)
{
    uint3 v = uint3(p);
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v >> 16u;
}
float3 NoiseTileWrap(float3 v, bool bTiling, float RepeatSize)
{
    return bTiling ? (frac(v / RepeatSize) * RepeatSize) : v;
}
float4 NoisePerlinRamp(float4 t)
{
    return t * t * t * (t * (t * 6.0f - 15.0f) + 10.0f);
}
float4 NoiseMGradient(int seed, float3 offset)
{
    uint rand = NoiseRand3DPCG16(int3(seed, 0, 0)).x;
    uint3 bits = uint3(rand, rand, rand) & uint3(0x8000u, 0x4000u, 0x2000u);
    float3 direction = float3(bits) * float3(1.0f / 16384.0f, 1.0f / 8192.0f, 1.0f / 4096.0f) - 1.0f;
    return float4(direction, dot(direction, offset));
}
float3 NoiseLatticeSeeds(float3 v, bool bTiling, float RepeatSize, out float s000, out float s001, out float s010, out float s011, out float s100, out float s101, out float s110, out float s111)
{
    float3 fv = frac(v);
    float3 iv = floor(v);
    const float3 primes = float3(19.0f, 47.0f, 101.0f);
    if (bTiling)
    {
        s000 = dot(primes, NoiseTileWrap(iv, true, RepeatSize));
        s100 = dot(primes, NoiseTileWrap(iv + float3(1.0f, 0.0f, 0.0f), true, RepeatSize));
        s010 = dot(primes, NoiseTileWrap(iv + float3(0.0f, 1.0f, 0.0f), true, RepeatSize));
        s110 = dot(primes, NoiseTileWrap(iv + float3(1.0f, 1.0f, 0.0f), true, RepeatSize));
        s001 = dot(primes, NoiseTileWrap(iv + float3(0.0f, 0.0f, 1.0f), true, RepeatSize));
        s101 = dot(primes, NoiseTileWrap(iv + float3(1.0f, 0.0f, 1.0f), true, RepeatSize));
        s011 = dot(primes, NoiseTileWrap(iv + float3(0.0f, 1.0f, 1.0f), true, RepeatSize));
        s111 = dot(primes, NoiseTileWrap(iv + float3(1.0f, 1.0f, 1.0f), true, RepeatSize));
    }
    else
    {
        s000 = dot(iv, primes);
        s100 = s000 + primes.x;
        s010 = s000 + primes.y;
        s110 = s100 + primes.y;
        s001 = s000 + primes.z;
        s101 = s100 + primes.z;
        s011 = s010 + primes.z;
        s111 = s110 + primes.z;
    }
    return fv;
}
float GradientNoise3D_ALU(float3 v, bool bTiling, float RepeatSize)
{
    float s000, s001, s010, s011, s100, s101, s110, s111;
    float3 fv = NoiseLatticeSeeds(v, bTiling, RepeatSize, s000, s001, s010, s011, s100, s101, s110, s111);
    float r000 = NoiseMGradient(int(s000), fv - float3(0.0f, 0.0f, 0.0f)).w;
    float r100 = NoiseMGradient(int(s100), fv - float3(1.0f, 0.0f, 0.0f)).w;
    float r010 = NoiseMGradient(int(s010), fv - float3(0.0f, 1.0f, 0.0f)).w;
    float r110 = NoiseMGradient(int(s110), fv - float3(1.0f, 1.0f, 0.0f)).w;
    float r001 = NoiseMGradient(int(s001), fv - float3(0.0f, 0.0f, 1.0f)).w;
    float r101 = NoiseMGradient(int(s101), fv - float3(1.0f, 0.0f, 1.0f)).w;
    float r011 = NoiseMGradient(int(s011), fv - float3(0.0f, 1.0f, 1.0f)).w;
    float r111 = NoiseMGradient(int(s111), fv - float3(1.0f, 1.0f, 1.0f)).w;
    float3 w = NoisePerlinRamp(float4(fv, 0.0f)).xyz;
    float i = lerp(lerp(r000, r100, w.x), lerp(r010, r110, w.x), w.y);
    float j = lerp(lerp(r001, r101, w.x), lerp(r011, r111, w.x), w.y);
    return lerp(i, j, w.z);
}
float NoiseRandBBS(float seed)
{
    float s = frac(seed / 4093.0f);
    s = frac(s * s * 4093.0f);
    s = frac(s * s * 4093.0f);
    return s;
}
float ValueNoise3D_ALU(float3 v, bool bTiling, float RepeatSize)
{
    float s000, s001, s010, s011, s100, s101, s110, s111;
    float3 fv = NoiseLatticeSeeds(v, bTiling, RepeatSize, s000, s001, s010, s011, s100, s101, s110, s111);
    float r000 = NoiseRandBBS(s000) * 2.0f - 1.0f;
    float r100 = NoiseRandBBS(s100) * 2.0f - 1.0f;
    float r010 = NoiseRandBBS(s010) * 2.0f - 1.0f;
    float r110 = NoiseRandBBS(s110) * 2.0f - 1.0f;
    float r001 = NoiseRandBBS(s001) * 2.0f - 1.0f;
    float r101 = NoiseRandBBS(s101) * 2.0f - 1.0f;
    float r011 = NoiseRandBBS(s011) * 2.0f - 1.0f;
    float r111 = NoiseRandBBS(s111) * 2.0f - 1.0f;
    float3 w = NoisePerlinRamp(float4(fv, 0.0f)).xyz;
    float i = lerp(lerp(r000, r100, w.x), lerp(r010, r110, w.x), w.y);
    float j = lerp(lerp(r001, r101, w.x), lerp(r011, r111, w.x), w.y);
    return lerp(i, j, w.z);
}
float SimplexNoise3D_ALU(float3 v, bool bTiling, float RepeatSize)
{
    float3 tet = floor(v + (v.x + v.y + v.z) / 3.0f);
    float3 base = tet - (tet.x + tet.y + tet.z) / 6.0f;
    float3 f = v - base;
    float3 g = step(f.yzx, f.xyz);
    float3 h = 1.0f - g.zxy;
    float3 a1 = min(g, h) - 1.0f / 6.0f;
    float3 a2 = max(g, h) - 1.0f / 3.0f;
    float4x3 T = float4x3(base, base + a1, base + a2, base + 0.5f);
    float4x3 fv = float4x3(v - T[0], v - T[1], v - T[2], v - T[3]);
    float4 d = float4(dot(fv[0], fv[0]), dot(fv[1], fv[1]), dot(fv[2], fv[2]), dot(fv[3], fv[3]));
    float4 s = saturate(2.0f * d);
    const float kScale = 1024.0f / 375.0f;
    float4 sv = kScale + s * (-3.0f * kScale + s * (3.0f * kScale - s * kScale));
    float val = 0.0f;
    for (int idx = 0; idx < 4; ++idx)
    {
        uint3 r = NoiseRand3DPCG16(int3(floor(NoiseTileWrap(6.0f * T[idx] + 0.5f, bTiling, RepeatSize))));
        float3 grad = float3(r.xxx & uint3(0x8000u, 0x4000u, 0x2000u)) * float3(1.0f / 16384.0f, 1.0f / 8192.0f, 1.0f / 4096.0f) - 1.0f;
        val += sv[idx] * dot(grad, fv[idx]);
    }
    return val;
}
float VoronoiNoise3D_ALU(float3 v, int Quality, bool bTiling, float RepeatSize)
{
    float3 fv = frac(v), fv2 = frac(v + 0.5f);
    float3 iv = floor(v), iv2 = floor(v + 0.5f);
    float minDist = 100.0f;
    float3 off = float3(0.0f, 0.0f, 0.0f);
    if (Quality == 3)
    {
        for (off.x = -1.0f; off.x <= 1.0f; ++off.x)
        for (off.y = -1.0f; off.y <= 1.0f; ++off.y)
        for (off.z = -1.0f; off.z <= 1.0f; ++off.z)
        {
            float3 rnd = float3(NoiseRand3DPCG16(int3(NoiseTileWrap(iv2 + off, bTiling, RepeatSize)))) / 65535.0f - 0.5f;
            float3 p = off + normalize(rnd) * 0.3090f;
            float3 d = fv2 - p;
            minDist = min(minDist, dot(d, d));
        }
    }
    else
    {
        for (off.x = 0.0f; off.x <= 1.0f; ++off.x)
        for (off.y = 0.0f; off.y <= 1.0f; ++off.y)
        for (off.z = 0.0f; off.z <= 1.0f; ++off.z)
        {
            float3 rnd = float3(NoiseRand3DPCG16(int3(NoiseTileWrap(iv + off, bTiling, RepeatSize)))) / 65535.0f - 0.5f;
            float3 pt = Quality <= 2 ? normalize(rnd) * 0.2588f : rnd;
            float3 d = fv - (off + pt);
            minDist = min(minDist, dot(d, d));
            if (Quality == 2)
            {
                float3 rnd2 = float3(NoiseRand3DPCG16(int3(NoiseTileWrap(iv2 + off, bTiling, RepeatSize) + 467.0f))) / 65535.0f - 0.5f;
                float3 d2 = fv2 - (off + normalize(rnd2) * 0.2588f);
                minDist = min(minDist, dot(d2, d2));
            }
        }
    }
    return sqrt(minDist) * 2.0f - 1.0f;
}
float Noise3D_Multiplexer(int Function, float3 Position, int Quality, bool bTiling, float RepeatSize)
{
    if (Function == 0) return SimplexNoise3D_ALU(Position, bTiling, RepeatSize);
    if (Function == 1 || Function == 2 || Function == 3) return GradientNoise3D_ALU(Position, bTiling, RepeatSize);
    if (Function == 4) return ValueNoise3D_ALU(Position, bTiling, RepeatSize);
    return VoronoiNoise3D_ALU(Position, Quality, bTiling, RepeatSize);
}
MaterialFloat MaterialExpressionNoise(float3 Position, float Scale, int Quality, int Function, bool bTurbulence, uint Levels, float OutputMin, float OutputMax, float LevelScale, float FilterWidth, bool bTiling, float RepeatSize)
{
    Position *= Scale;
    FilterWidth *= Scale;
    float Out = 0.0f;
    float OutScale = 1.0f;
    float InvLevelScale = 1.0f / LevelScale;
    [loop] for (uint i = 0u; i < Levels; ++i)
    {
        OutScale *= saturate(1.0f - FilterWidth);
        float sampleVal = Noise3D_Multiplexer(Function, Position, Quality, bTiling, RepeatSize);
        Out += (bTurbulence ? abs(sampleVal) : sampleVal) * OutScale;
        Position *= LevelScale;
        RepeatSize *= LevelScale;
        OutScale *= InvLevelScale;
        FilterWidth *= LevelScale;
    }
    if (!bTurbulence) { Out = Out * 0.5f + 0.5f; }
    return lerp(OutputMin, OutputMax, Out);
}
"#;

/// Return the self-contained HLSL implementation of Unreal's multi-octave noise expression.
pub(super) fn hlsl_noise_helpers() -> &'static str {
    NOISE_HLSL_HELPERS
}

/// Emit the HLSL invocation for one Noise expression with statically baked parameters.
pub(super) fn format_noise_call(
    expr: &FNoiseExpression,
    pos_reg: usize,
    filter_reg: usize,
) -> String {
    let FNoiseExpression {
        scale,
        quality,
        noise_function,
        turbulence,
        levels,
        output_min,
        output_max,
        level_scale,
        tiling,
        repeat_size,
    } = *expr;
    let func = i32::from(noise_function);
    let repeat = repeat_size as f32;
    format!(
        "MaterialExpressionNoise(r{pos_reg},{scale:?},{quality},{func},{turbulence},{levels}u,{output_min:?},{output_max:?},{level_scale:?},r{filter_reg}.x,{tiling},{repeat:?}).xxx"
    )
}

/// Read an integer tag with fallback to Unreal's UMaterialExpressionNoise constructor default.
fn read_int(tags: &[Tag<'_>], key: &str, default: i32) -> Result<i32, String> {
    let Some(tag) = tags.iter().find(|t| t.name == key) else {
        return Ok(default);
    };
    FArchive::new(tag.data)
        .i32(key)
        .map_err(|e| format!("Noise.{key}: {e}"))
}

/// Decode ENoiseFunction from either legacy byte ordinal or serialized enum FName.
fn parse_noise_function(package: &FPackage, tags: &[Tag<'_>]) -> Result<u8, String> {
    let Some(tag) = tags.iter().find(|t| t.name == "NoiseFunction") else {
        return Ok(0);
    };
    if let [byte] = tag.data {
        return Ok((*byte).min(5));
    }
    let name = package
        .names
        .resolve(&mut FArchive::new(tag.data))
        .map_err(|e| format!("Noise.NoiseFunction: {e}"))?;
    match name.rsplit("::").next() {
        Some("NOISEFUNCTION_SimplexTex") => Ok(0),
        Some("NOISEFUNCTION_GradientTex") => Ok(1),
        Some("NOISEFUNCTION_GradientTex3D") => Ok(2),
        Some("NOISEFUNCTION_GradientALU") => Ok(3),
        Some("NOISEFUNCTION_ValueALU") => Ok(4),
        Some("NOISEFUNCTION_VoronoiALU") => Ok(5),
        _ => Err(format!("Unsupported noise function {name}")),
    }
}

/// Decode WorldPositionOriginType on UMaterialExpressionNoise to detect camera-relative inputs.
fn parse_origin_camera_relative(package: &FPackage, tags: &[Tag<'_>]) -> Result<bool, String> {
    let Some(tag) = tags.iter().find(|t| t.name == "WorldPositionOriginType") else {
        return Ok(false);
    };
    if let [byte] = tag.data {
        return Ok(*byte == 1);
    }
    let name = package
        .names
        .resolve(&mut FArchive::new(tag.data))
        .map_err(|e| format!("Noise.WorldPositionOriginType: {e}"))?;
    Ok(matches!(name.rsplit("::").next(), Some("CameraRelative")))
}

/// Parse UMaterialExpressionNoise properties matching UE constructor defaults when omitted.
pub(super) fn parse_noise(
    package: &FPackage,
    tags: &[Tag<'_>],
) -> Result<(FNoiseExpression, bool), String> {
    let scalar = |key: &str, default: f32| -> Result<f32, String> {
        let Some(tag) = tags.iter().find(|t| t.name == key) else {
            return Ok(default);
        };
        Ok(Value::components::<1>(tag.data).map_err(|e| format!("Noise.{key}: {e}"))?[0])
    };
    let flag = |key: &str, default: bool| -> bool {
        tags.iter()
            .find(|t| t.name == key)
            .map_or(default, |t| t.flags & 16 != 0)
    };
    let expr = FNoiseExpression {
        scale: scalar("Scale", 1.)?,
        quality: read_int(tags, "Quality", 1)?.clamp(1, 4),
        noise_function: parse_noise_function(package, tags)?,
        turbulence: flag("bTurbulence", true),
        levels: read_int(tags, "Levels", 6)?.clamp(1, 10),
        output_min: scalar("OutputMin", -1.)?,
        output_max: scalar("OutputMax", 1.)?,
        level_scale: scalar("LevelScale", 2.)?.max(1e-4),
        tiling: flag("bTiling", false),
        repeat_size: read_int(tags, "RepeatSize", 512)?.max(1) as u32,
    };
    let camera_relative = parse_origin_camera_relative(package, tags)?;
    Ok((expr, camera_relative))
}
