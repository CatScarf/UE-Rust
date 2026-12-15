use std::ops::Range;

/// Skip comments and literals so braces and entry names inside them never affect chunk boundaries.
fn tokens(source: &str) -> Result<Vec<Range<usize>>, String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let first = bytes[i];
        i += 1;
        match first {
            b'/' if bytes.get(i) == Some(&b'/') => {
                i += bytes[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .unwrap_or(bytes.len() - i);
            }
            b'/' if bytes.get(i) == Some(&b'*') => {
                i += 1;
                i += source[i..]
                    .find("*/")
                    .ok_or_else(|| format!("Unterminated comment at byte {start}"))?
                    + 2;
            }
            b'"' | b'\'' => loop {
                let c = *bytes
                    .get(i)
                    .ok_or_else(|| format!("Unterminated literal at byte {start}"))?;
                i += 1;
                if c == first {
                    break;
                }
                if c == b'\\' {
                    i += 1;
                }
            },
            c if c.is_ascii_whitespace() => {}
            c if c.is_ascii_alphanumeric() || c == b'_' => {
                while bytes
                    .get(i)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    i += 1;
                }
                out.push(start..i);
            }
            c if c.is_ascii() => out.push(start..i),
            _ => {
                i = start
                    + source[start..]
                        .chars()
                        .next()
                        .ok_or("Invalid source offset")?
                        .len_utf8()
            }
        }
    }
    Ok(out)
}

/// Select one macro-named sampling overload, retaining its native conditional body.
pub fn texture_sample_2d(bytes: &[u8]) -> Result<&[u8], String> {
    let source = std::str::from_utf8(bytes).map_err(|e| format!("Decode texture helpers: {e}"))?;
    let spans = tokens(source).map_err(|e| format!("Tokenize sample overloads: {e}"))?;
    let words: Vec<_> = spans.iter().map(|s| &source[s.clone()]).collect();
    let signature = [
        "TS_VECTOR4",
        "TS_FN",
        "(",
        "Texture2DSample",
        ")",
        "(",
        "TS_TEXTURE2D",
        "Tex",
        ",",
        "SamplerState",
        "Sampler",
        ",",
        "float2",
        "UV",
        ")",
        "{",
    ];
    let index = words
        .windows(signature.len())
        .position(|s| s == signature)
        .ok_or("Missing float2 Texture2DSample overload")?;
    let mut depth = 1;
    for i in index + signature.len()..words.len() {
        match words[i] {
            "{" => depth += 1,
            "}" => {
                depth -= 1;
                if depth == 0 {
                    return Ok(&bytes[spans[index].start..spans[i].end]);
                }
            }
            _ => {}
        }
    }
    Err("Unterminated Texture2DSample overload".into())
}

/// Drop only the known unused include preamble of a self-contained permutation.
pub fn standalone_body<'a>(bytes: &'a [u8], headers: &[&str]) -> Result<&'a [u8], String> {
    let source = std::str::from_utf8(bytes).map_err(|e| format!("Decode shader preamble: {e}"))?;
    let mut body = source.trim_start_matches('\u{feff}');
    for header in headers {
        loop {
            body = body.trim_start();
            if body.starts_with("//") {
                body = body
                    .split_once('\n')
                    .ok_or("Missing shader after comment")?
                    .1;
            } else if body.starts_with("/*") {
                body = body
                    .split_once("*/")
                    .ok_or("Unterminated shader comment")?
                    .1;
            } else {
                break;
            }
        }
        let (line, tail) = body.split_once('\n').ok_or("Missing shader body")?;
        let name = line.strip_prefix("#include").map(str::trim);
        if name != Some(format!("\"{header}\"").as_str()) {
            return Err(format!(
                "Expected include {header} before standalone permutation"
            ));
        }
        body = tail;
    }
    Ok(body.as_bytes())
}

/// Locate one complete function with no conditional code or attributes inside its declaration.
pub fn standalone_entry<'a>(bytes: &'a [u8], entry: &str) -> Result<&'a [u8], String> {
    FShaderDefinitions::parse(bytes)
        .map_err(|e| format!("Parse {entry}: {e}"))?
        .definition(entry, None)
        .map_err(|e| format!("Entry {entry}: {e}"))
}

/// Match simple named input parameters and reject richer signatures.
fn matches_parameters(words: &[&str], parameters: &[&str]) -> bool {
    let mut cursor = 0;
    for (index, parameter) in parameters.iter().enumerate() {
        if index > 0 {
            if words.get(cursor) != Some(&",") {
                return false;
            }
            cursor += 1;
        }
        // HLSL direction qualifiers do not change the parameter type.
        if matches!(words.get(cursor), Some(&"in" | &"inout" | &"out")) {
            cursor += 1;
        }
        if words.get(cursor) == Some(&"const") {
            cursor += 1;
        }
        if words.get(cursor) != Some(parameter) {
            return false;
        }
        cursor += 2;
        if words.get(cursor) == Some(&"=") {
            if *parameter != "bool" || !matches!(words.get(cursor + 1), Some(&"true" | &"false")) {
                return false;
            }
            cursor += 2;
        }
    }
    words.get(cursor) == Some(&")")
}

pub struct FShaderDefinitions<'a> {
    bytes: &'a [u8],
    spans: Vec<Range<usize>>,
    words: Vec<&'a str>,
}

impl<'a> FShaderDefinitions<'a> {
    /// Tokenize each mounted header once across all requested overloads.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let source = std::str::from_utf8(bytes).map_err(|e| format!("Decode shader text: {e}"))?;
        let spans = tokens(source).map_err(|e| format!("Tokenize header: {e}"))?;
        let words = spans.iter().map(|r| &source[r.clone()]).collect();
        Ok(Self {
            bytes,
            spans,
            words,
        })
    }

    /// Append selected definitions in dependency order, preserving their original bytes.
    pub fn append(
        &self,
        output: &mut Vec<u8>,
        functions: &[(&str, &[&str])],
    ) -> Result<(), String> {
        for &(entry, parameters) in functions {
            let body = self
                .definition(entry, Some(parameters))
                .map_err(|e| format!("Overload {entry}({}): {e}", parameters.join(", ")))?;
            output.push(b'\n');
            output.extend_from_slice(body);
        }
        Ok(())
    }

    /// Link a named structure while preserving its native conditional fields.
    pub fn structure(&self, name: &str) -> Result<&'a [u8], String> {
        let start = self
            .words
            .windows(3)
            .position(|w| w == ["struct", name, "{"])
            .ok_or_else(|| format!("Missing structure {name}"))?;
        let mut depth = 1;
        for i in start + 3..self.words.len() {
            match self.words[i] {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth == 0 && self.words.get(i + 1) == Some(&";") {
                        return Ok(&self.bytes[self.spans[start].start..self.spans[i + 1].end]);
                    }
                }
                _ => {}
            }
        }
        Err(format!("Unterminated structure {name}"))
    }

    /// Find a unique function body after filtering overloads by the requested parameter types.
    fn definition(&self, entry: &str, parameters: Option<&[&str]>) -> Result<&'a [u8], String> {
        self.extract(entry, parameters, false)
            .map_err(|e| format!("Standalone {entry}: {e}"))
    }

    /// Preserve conditional bodies for a subsequent full DXC preprocessing pass.
    pub fn conditional(&self, entry: &str, parameters: &[&str]) -> Result<&'a [u8], String> {
        self.extract(entry, Some(parameters), true)
            .map_err(|e| format!("Conditional {entry}: {e}"))
    }

    /// Select a single overload with a balanced body and optional nested directives.
    fn extract(
        &self,
        entry: &str,
        parameters: Option<&[&str]>,
        conditional: bool,
    ) -> Result<&'a [u8], String> {
        let Self {
            bytes,
            spans,
            words,
        } = self;
        let mut selected = None;
        for (i, head) in words.windows(3).enumerate() {
            if head[1] != entry
                || head[2] != "("
                || !(matches!(
                    head[0],
                    "void"
                        | "bool"
                        | "float"
                        | "float2"
                        | "float3"
                        | "float4"
                        | "half"
                        | "half2"
                        | "half3"
                        | "half3x3"
                        | "float3x3"
                        | "half4"
                        | "MaterialFloat4"
                        | "uint"
                        | "uint2"
                        | "uint3"
                        | "uint4"
                        | "int"
                        | "int2"
                        | "int3"
                        | "int4"
                ) || words
                    .windows(3)
                    .any(|decl| decl == ["struct", head[0], "{"]))
                || parameters.is_some_and(|p| !matches_parameters(&words[i + 3..], p))
            {
                continue;
            }
            if i > 0 && words[i - 1] == "]" {
                return Err(format!("Attributed entry {entry} requires preprocessing"));
            }
            let mut depth = 0usize;
            for (j, word) in words.iter().enumerate().skip(i + 3) {
                match *word {
                    "#" if !conditional => {
                        return Err(format!("Directive in {entry} requires full preprocessing"));
                    }
                    ";" if depth == 0 => break,
                    "{" => depth += 1,
                    "}" => {
                        depth = depth
                            .checked_sub(1)
                            .ok_or_else(|| format!("Unexpected closing brace in {entry}"))?;
                        if depth == 0 {
                            if selected.is_some() {
                                return Err(format!("Ambiguous entry {entry}"));
                            }
                            selected = Some(&bytes[spans[i].start..spans[j].end]);
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        selected.ok_or_else(|| format!("No complete standalone definition for {entry}"))
    }
}

/// Append a declaration group bounded by two independent top-level symbols.
fn group(out: &mut Vec<u8>, source: &str, start: &str, end: &str) -> Result<(), String> {
    let first = source
        .find(start)
        .ok_or_else(|| format!("No declaration {start}"))?;
    let block = &source[first..];
    let stop = block
        .find(end)
        .ok_or_else(|| format!("Missing boundary {end} after {start}"))?;
    out.extend_from_slice(&block.as_bytes()[..stop]);
    out.push(b'\n');
    Ok(())
}

/// Link the atmosphere integration kernel and its optical dependencies from the shader mount.
pub fn sky_atmosphere(
    common: &[u8],
    atmosphere_common: &[u8],
    atmosphere: &[u8],
) -> Result<Vec<u8>, String> {
    let common = std::str::from_utf8(common).map_err(|e| format!("Decode common geometry: {e}"))?;
    let medium = std::str::from_utf8(atmosphere_common)
        .map_err(|e| format!("Decode optical functions: {e}"))?;
    let sky = std::str::from_utf8(atmosphere)
        .map_err(|e| format!("Decode atmosphere integration: {e}"))?;
    let mut out = Vec::new();
    for (source, start, end) in [
        (
            common,
            "float2 RayIntersectSphere(",
            "/** Transforms a vector from tangent space to world space",
        ),
        (
            medium,
            "float2 FromUnitToSubUvs(",
            "float4 GetAerialPerspectiveLuminanceTransmittance(",
        ),
        (
            medium,
            "void fromTransmittanceLutUVs(",
            "float3x3 GetSkyViewLutReferential(",
        ),
        (
            medium,
            "float3 EncodeTransmittance(",
            "#if AP_SUPPORT_SAMPLE_ATMOSHPERE",
        ),
        (
            medium,
            "float3 GetAlbedo(",
            "#endif //AP_SUPPORT_SAMPLE_ATMOSHPERE",
        ),
        (
            sky,
            "float RaySphereIntersectNearest(",
            "float4 GetScreenTranslatedWorldPos(",
        ),
        (
            sky,
            "bool MoveToTopAtmosphere(",
            "void UvToLutTransmittanceParams(",
        ),
        (
            sky,
            "void UvToLutTransmittanceParams(",
            "#if VIEWDATA_AVAILABLE",
        ),
        (sky, "float3 GetMultipleScattering(", "float StartDepthZ;"),
    ] {
        group(&mut out, source, start, end)
            .map_err(|e| format!("Link sky function {start}: {e}"))?;
    }
    for entry in [
        "RenderTransmittanceLutCS",
        "RenderMultiScatteredLuminanceLutCS",
        "RenderSkyViewLutCS",
    ] {
        let start = sky
            .find(&format!("void {entry}("))
            .ok_or_else(|| format!("Missing atmosphere entry {entry}"))?;
        let source = &sky[start..];
        let end = source
            .find("\n}")
            .ok_or_else(|| format!("Incomplete atmosphere entry {entry}"))?
            + 2;
        let functions = FShaderDefinitions::parse(&source.as_bytes()[..end])
            .map_err(|e| format!("Parse atmosphere entry {entry}: {e}"))?;
        let body = functions
            .extract(entry, None, true)
            .map_err(|e| format!("Extract atmosphere entry {entry}: {e}"))?;
        out.extend_from_slice(body);
        out.push(b'\n');
    }
    Ok(out)
}

/// Resolve native page projection, material decoding and output quantization for the tile pass.
fn lumen_card_lighting(
    out: &mut Vec<u8>,
    cards: &str,
    surface: &[u8],
    tiles: &[u8],
    quantization: &[u8],
    boost: &[u8],
) -> Result<(), String> {
    let tiles = std::str::from_utf8(tiles).map_err(|e| format!("Decode card tiles: {e}"))?;
    let data = std::str::from_utf8(surface).map_err(|e| format!("Decode surface material: {e}"))?;
    let quantization =
        std::str::from_utf8(quantization).map_err(|e| format!("Decode quantization: {e}"))?;
    let boost = std::str::from_utf8(boost).map_err(|e| format!("Decode diffuse color: {e}"))?;
    group(out, tiles, "struct FCardTileData", "uint PackCardTileData")
        .map_err(|e| format!("Bind packed card tiles: {e}"))?;
    group(
        out,
        cards,
        "struct FLumenCardPageData",
        "RWStructuredBuffer<uint4> RWLumenCardPageUpdateData",
    )
    .map_err(|e| format!("Link card page declaration: {e}"))?;
    let pages = cards
        .replace(
            "LumenCardPageDataBuffer[BaseOffset",
            "Scene[ViewMin.x + BaseOffset",
        )
        .replace(
            "LumenCardPageUpdateDataBuffer[CardPageId]",
            "asuint(Scene[ViewMin.y + CardPageId])",
        );
    group(
        out,
        &pages,
        "FLumenCardPageData GetLumenCardPageData(",
        "void SetCardPageUpdateData",
    )
    .map_err(|e| format!("Bind card page stream: {e}"))?;
    group(
        out,
        cards,
        "float3 GetCardLocalPosition(",
        "float3 GetCardWorldPosition(",
    )
    .map_err(|e| format!("Bind local surface coordinates: {e}"))?;
    group(
        out,
        cards,
        "float3 GetCardWorldPosition(",
        "uint2 GetCardPageSizeInTexels(",
    )
    .map_err(|e| format!("Bind world surface coordinates: {e}"))?;
    link_card_diffuse(out, boost).map_err(|e| format!("Link card diffuse response: {e}"))?;
    let material = data
        .find("float3 DecodeSurfaceCacheCardSpaceNormal(")
        .ok_or("Missing surface normal decoder")?;
    out.push(b'\n');
    out.extend_from_slice(
        data[material..]
            .replace("LumenCardScene.", "")
            .replace(
                "float DiffuseColorBoost;",
                "static float DiffuseColorBoost;",
            )
            .as_bytes(),
    );
    out.extend_from_slice(
        b"\n#undef MakeFinite\n#undef Luminance\n#undef length2\n#undef Texture2DSampleLevel\n",
    );
    let start = quantization
        .find("float3 TargetFormatQuantizationError;")
        .ok_or("Missing target format quantization parameter")?;
    out.extend_from_slice(
        quantization[start..]
            .replace(
                "float3 TargetFormatQuantizationError;",
                "static const float3 TargetFormatQuantizationError=float3(1./64.,1./64.,1./32.);",
            )
            .as_bytes(),
    );
    out.push(b'\n');
    Ok(())
}

/// Link a mounted compute body without propagating its platform thread-group attributes.
fn compute_kernel(source: &str, entry: &str) -> Result<String, String> {
    let marker = format!("void {entry}(");
    let first = source
        .find(&marker)
        .ok_or_else(|| format!("Missing compute entry {entry}"))?;
    let block = &source[first..];
    let last = block
        .find("\n}")
        .ok_or_else(|| format!("Incomplete compute kernel {entry}"))?
        + 2;
    let body = &block[..last];
    Ok(body
        .replace(" : SV_DispatchThreadID", "")
        .replace(" : SV_GroupID", "")
        .replace(" : SV_GroupThreadID", ""))
}

/// Bind native tile formats and light selection to the shared surface cache library.
pub fn lumen_direct_lighting(
    output: &mut Vec<u8>,
    tiles: &[u8],
    lighting: &[u8],
    direct: &[u8],
    culling: &[u8],
    common: &[u8],
) -> Result<(), String> {
    let tiles = std::str::from_utf8(tiles).map_err(|e| format!("Decode light tiles: {e}"))?;

    let direct = std::str::from_utf8(direct).map_err(|e| format!("Decode shadow packing: {e}"))?;
    let culling = std::str::from_utf8(culling)
        .map_err(|e| format!("Decode light selection: {e}"))?
        .replace("\r\n", "\n");
    let culling = culling.as_str();
    output.extend_from_slice(
        br#"
#ifndef BitFieldExtractU32
#define BitFieldExtractU32(value,width,offset) (((value)>>(offset))&((1u<<(width))-1u))
#endif
#define MAX_LIGHT_SAMPLES 8
"#,
    );
    group(
        output,
        tiles,
        "struct FLightTileForCompactionPass",
        "float4x4 FrustumTranslatedWorldToClip",
    )
    .map_err(|e| format!("Link light tile formats: {e}"))?;
    group(
        output,
        direct,
        "struct FShadowTrace",
        "#define LUMEN_COLORED_LIGHT_FUNCTION_ATLAS",
    )
    .map_err(|e| format!("Link shadow trace packing: {e}"))?;
    group(
        output,
        culling,
        "struct FLightSample\n",
        "float GetLightWeight(",
    )
    .map_err(|e| format!("Link ranked light samples: {e}"))?;
    let shadow =
        FShaderDefinitions::parse(lighting).map_err(|e| format!("Parse surface bias: {e}"))?;
    shadow
        .append(
            output,
            &[
                ("GetCardBiasForShadowing", &["float3", "float3", "float"]),
                (
                    "GetCardWorldPositionForShadowing",
                    &["float3", "float3", "float3", "float"],
                ),
            ],
        )
        .map_err(|e| format!("Link card shadow bias: {e}"))?;
    let common = std::str::from_utf8(common).map_err(|e| format!("Decode light geometry: {e}"))?;
    let mut reduction = Vec::new();
    group(
        &mut reduction,
        culling,
        "groupshared uint SharedScratchMemory[THREADGROUP_SIZE]",
        "uint GroupReadThreadFirst(",
    )
    .map_err(|e| format!("Bind card wave reductions: {e}"))?;
    group(&mut reduction, common, "uint2 ZOrder2D(", "uint3 ZOrder3D(")
        .map_err(|e| format!("Bind card quad order: {e}"))?;
    let reduction =
        String::from_utf8(reduction).map_err(|e| format!("Decode tile reductions: {e}"))?;
    output.extend_from_slice(b"\n#if UE_INLINE_RAY_TRACING\n");
    output.extend_from_slice(
        reduction
            .replace("THREADGROUP_SIZE", "64")
            .replace("WAVE_OP_WAVE_SIZE > 0", "1")
            .replace("SharedScratchMemory", "CardReductionScratch")
            .replace("GetGroupMin", "CardGroupMin")
            .replace("GetGroupMax", "CardGroupMax")
            .replace("ZOrder2D", "CardQuadOrder")
            .replace("UNROLL", "[unroll]")
            .as_bytes(),
    );
    output.extend_from_slice(b"\n#endif\n");
    let mut factors = Vec::new();
    group(
        &mut factors,
        common,
        "float3 LuminanceFactors(",
        "MaterialFloat Luminance(",
    )
    .map_err(|e| format!("Link ranking luminance: {e}"))?;
    let factors =
        String::from_utf8(factors).map_err(|e| format!("Decode luminance weights: {e}"))?;
    output.extend_from_slice(
        factors
            .replace("LuminanceFactors", "CardLightLuminanceFactors")
            .replace(
                "#if WORKING_COLOR_SPACE_IS_SRGB || MATERIAL_DOMAIN_UI",
                "#if 1",
            )
            .as_bytes(),
    );
    let mut geometry = Vec::new();
    group(
        &mut geometry,
        common,
        "MaterialFloat ComputeSquaredDistanceFromBoxToPoint(",
        "float ComputeDistanceFromBoxToPointInside(",
    )
    .map_err(|e| format!("Link card distance: {e}"))?;
    let geometry = String::from_utf8(geometry).map_err(|e| format!("Decode box distance: {e}"))?;
    output.extend_from_slice(geometry.replace("MaterialFloat", "float").as_bytes());
    group(
        output,
        culling,
        "bool DoesLightInfluenceSphereAffectCardPageUVRange(",
        "bool DoesLightAffectCardPageUVRange(",
    )
    .map_err(|e| format!("Link light sphere query: {e}"))?;
    Ok(())
}

/// Assemble the reflection capture compute permutation and Lumen's explicit footprint lookup.
pub fn reflection_environment(
    shaders: &[u8],
    shared: &[u8],
    tracing: &[u8],
) -> Result<Vec<u8>, String> {
    let shaders =
        std::str::from_utf8(shaders).map_err(|e| format!("Decode reflection shaders: {e}"))?;
    let shared =
        std::str::from_utf8(shared).map_err(|e| format!("Decode reflection definitions: {e}"))?;
    let tracing =
        std::str::from_utf8(tracing).map_err(|e| format!("Decode Lumen sky lookup: {e}"))?;
    let shaders = shaders.replace("\r\n", "\n");
    let shaders = shaders.as_str();
    let mut out = Vec::new();
    for define in [
        "REFLECTION_CAPTURE_ROUGHEST_MIP",
        "REFLECTION_CAPTURE_ROUGHNESS_MIP_SCALE",
    ] {
        let prefix = format!("#define {define} ");
        let line = shared
            .lines()
            .find(|line| line.starts_with(&prefix))
            .ok_or_else(|| format!("Missing reflection constant {define}"))?;
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
    group(
        &mut out,
        shared,
        "float ComputeReflectionCaptureRoughnessFromMip(",
        "// ReflectionStruct.",
    )
    .map_err(|e| format!("Link capture roughness: {e}"))?;
    group(
        &mut out,
        shaders,
        "float3 GetCubemapVector(",
        "void GetCubemapTangent(",
    )
    .map_err(|e| format!("Link cube projection: {e}"))?;
    group(
        &mut out,
        shaders,
        "float4 SampleCubemap(",
        "#ifdef USE_COMPUTE\nint FaceThreadGroupSize",
    )
    .map_err(|e| format!("Link cube sampling: {e}"))?;
    for entry in ["DownsampleCS", "FilterCS"] {
        let body = compute_kernel(shaders, entry).map_err(|e| format!("Link {entry}: {e}"))?;
        let (head, rest) = body
            .split_once("#else // USE_COMPUTE")
            .ok_or_else(|| format!("Missing pixel branch in {entry}"))?;
        let (_, tail) = rest
            .split_once("#endif // USE_COMPUTE")
            .ok_or_else(|| format!("Missing shared body in {entry}"))?;
        if !tail.contains("OutTextureMipColor[") || !head.contains("ValidDispatchCoord") {
            return Err(format!("Unexpected reflection capture bindings in {entry}"));
        }
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(tail.as_bytes());
        out.push(b'\n');
    }
    append_sky_irradiance(&mut out, shaders, shared)
        .map_err(|e| format!("Link diffuse projection: {e}"))?;
    let default_resolution = tracing
        .lines()
        .find(|line| {
            line.starts_with("#define LUMEN_DEFAULT_SKYLIGHT_PREFILTER_CUBEMAP_RESOLUTION ")
        })
        .ok_or("Missing sky trace footprint")?;
    out.extend_from_slice(default_resolution.as_bytes());
    out.push(b'\n');
    append_sky_lookup(&mut out, tracing).map_err(|e| format!("Link probe sky radiance: {e}"))?;
    Ok(out)
}

/// Link the mounted 64-thread projection and the matching diffuse polynomial evaluator.
fn append_sky_irradiance(out: &mut Vec<u8>, shaders: &str, shared: &str) -> Result<(), String> {
    group(
        out,
        shaders,
        "groupshared FThreeBandSHVectorRGB IrradianceSHShared",
        "[numthreads(THREADGROUP_SIZE_X, THREADGROUP_SIZE_Y, 1)]",
    )
    .map_err(|e| format!("Link irradiance sample kernel: {e}"))?;
    let body = compute_kernel(shaders, "ComputeSkyEnvMapDiffuseIrradianceCS")
        .map_err(|e| format!("Read sky reduction kernel: {e}"))?;
    if !body.contains("OutIrradianceEnvMapSH[7]")
        || !body.contains("GroupMemoryBarrierWithGroupSync()")
    {
        return Err("Unexpected sky SH output layout or reduction".into());
    }
    out.extend_from_slice(body.as_bytes());
    out.push(b'\n');
    group(
        out,
        shared,
        "float3 GetSkySHDiffuse(",
        "float3 GetSkySHDiffuseSimple(",
    )
    .map_err(|e| format!("Link diffuse sky evaluation: {e}"))
}

/// Supply the dynamic sky bindings explicitly without introducing a global view uniform.
fn append_sky_lookup(out: &mut Vec<u8>, tracing: &str) -> Result<(), String> {
    let signature =
        "float3 EvaluateSkyRadiance(float3 Direction, float PrefilterCubemapResolution)";
    let first = tracing
        .find(signature)
        .ok_or("Missing sky footprint overload")?;
    let body = tracing[first..]
        .split_once("float3 EvaluateSkyRadiance(float3 Direction)")
        .ok_or("Missing default sky overload")?
        .0;
    let mut linked = body.to_owned();
    for (key, value) in [
        (
            signature,
            "float3 EvaluateSkyRadiance(float3 Direction, float PrefilterCubemapResolution, float3 SkyColor)",
        ),
        ("ReflectionStruct.SkyLightParameters.y", "1.0f"),
        (
            "ReflectionStruct.SkyLightParameters.x",
            "float(NumMips - 1)",
        ),
        ("ReflectionStruct.SkyLightCubemap", "SourceCubemapTexture"),
        ("View.SkyLightColor.rgb", "SkyColor"),
    ] {
        if !linked.contains(key) {
            return Err(format!("Missing sky lookup binding {key}"));
        }
        linked = linked.replace(key, value);
    }
    out.extend_from_slice(linked.as_bytes());
    out.push(b'\n');
    Ok(())
}

/// Assemble the active card filtering and interpolation permutations from the shader mount.
pub fn lumen_radiosity(common: &[u8], kernels: &[u8]) -> Result<Vec<u8>, String> {
    let common =
        std::str::from_utf8(common).map_err(|e| format!("Decode radiosity coordinates: {e}"))?;
    let kernels =
        std::str::from_utf8(kernels).map_err(|e| format!("Decode radiosity kernels: {e}"))?;
    let mut output = Vec::new();
    for (start, end) in [
        (
            "uint2 GetProbeJitter(",
            "FRadiosityTileData GetRadiosityTile(",
        ),
        (
            "void UnswizzleRadiosityTileIndex(",
            "float2 CosineSampleHemisphereInverseFast(",
        ),
        (
            "#define PROBE_HEMISPHERE_HEMI_OCTAHEDRON",
            "float CalculateProbeVisibility(",
        ),
    ] {
        group(&mut output, common, start, end)
            .map_err(|e| format!("Resolve radiosity common block {start}: {e}"))?;
    }
    group(
        &mut output,
        kernels,
        "float CalculatePlaneWeight(",
        "[numthreads",
    )
    .map_err(|e| format!("Resolve card plane rejection: {e}"))?;
    let spatial = compute_kernel(kernels, "LumenRadiositySpatialFilterProbeRadiance")
        .map_err(|e| format!("Load spatial filter: {e}"))?;
    output.extend_from_slice(spatial.as_bytes());
    output.push(b'\n');
    let convert = compute_kernel(kernels, "LumenRadiosityConvertToSH")
        .map_err(|e| format!("Load SH projection: {e}"))?;
    if !convert.contains("TraceRadianceAtlas[") {
        return Err("Missing radiance source for SH projection".into());
    }
    output.extend_from_slice(
        convert
            .replace("TraceRadianceAtlas[", "FilteredTraceRadianceAtlas[")
            .as_bytes(),
    );
    output.push(b'\n');
    group(
        &mut output,
        kernels,
        "FTwoBandSHVectorRGB GetRadiosityProbeSH(",
        "#ifdef LumenRadiosityIntegrateCS",
    )
    .map_err(|e| format!("Resolve radiosity SH lookup: {e}"))?;
    let integrate = compute_kernel(kernels, "LumenRadiosityIntegrateCS")
        .map_err(|e| format!("Load radiosity integration: {e}"))?;
    let tile = "CardTileData[CardTileIndex]";
    if !integrate.contains(tile) {
        return Err("Missing indirect page list for radiosity integration".into());
    }
    output.extend_from_slice(
        integrate
            .replace(tile, "LoadIndirectTile(CardTileIndex)")
            .as_bytes(),
    );
    output.push(b'\n');
    Ok(output)
}

/// Require each texture access to match the mounted permutation before changing its binding.
fn bind_histogram_access(
    kernel: &mut String,
    expression: &str,
    access: &str,
) -> Result<(), String> {
    let spans = tokens(kernel).map_err(|e| format!("Index histogram accesses: {e}"))?;
    let pattern = tokens(expression).map_err(|e| format!("Index histogram operand: {e}"))?;
    if pattern.is_empty() {
        return Err("Empty histogram operand".into());
    }
    let mut found = spans.windows(pattern.len()).filter(|window| {
        window
            .iter()
            .zip(&pattern)
            .all(|(a, b)| kernel[a.clone()] == expression[b.clone()])
    });
    let Some(first) = found.next() else {
        return Err(format!("Missing histogram reference to {expression}"));
    };
    if found.next().is_some() {
        return Err(format!("Ambiguous histogram reference to {expression}"));
    }
    kernel.replace_range(first[0].start..first[first.len() - 1].end, access);
    Ok(())
}

/// Adapt scatter, carry and gather operations to a contiguous pair of words per bucket.
fn link_histogram_gather(
    out: &mut Vec<u8>,
    source: &str,
    definitions: &FShaderDefinitions<'_>,
) -> Result<(), String> {
    let first = source
        .lines()
        .find(|line| line.trim() == "#define GatherType uint")
        .ok_or("Missing 32-bit histogram gather permutation")?;
    let (_, gather) = source
        .rsplit_once(first)
        .ok_or("Histogram gather source changed")?;
    let gather_definitions = FShaderDefinitions::parse(gather.as_bytes())
        .map_err(|e| format!("Index 32-bit gather: {e}"))?;
    let carry = gather_definitions
        .conditional("InterlockedAddToTexture", &["uint", "GatherType"])
        .map_err(|e| format!("Link atomic carry: {e}"))?;
    let mut atomics = std::str::from_utf8(carry)
        .map_err(|e| format!("Decode atomic carry: {e}"))?
        .to_owned();
    for (word, lane) in ["x", "y"].into_iter().enumerate() {
        let texture = format!("HistogramScatter32Output[uint2(index*2 + {word} , 0)]");
        let packed = format!("SceneOutput[index].{lane}");
        bind_histogram_access(&mut atomics, &texture, &packed)
            .map_err(|e| format!("Bind histogram word {word}: {e}"))?;
    }
    out.extend_from_slice(b"\n#define GatherType uint\n");
    out.extend_from_slice(atomics.as_bytes());
    for name in [
        "GatherWeightsFromLDSToTempTexture_Helper",
        "GatherWeightsFromLDSToTempTexture",
    ] {
        out.push(b'\n');
        out.extend_from_slice(
            definitions
                .conditional(name, &["uint"])
                .map_err(|e| format!("Link histogram gather {name}: {e}"))?,
        );
    }
    Ok(())
}

/// Link the mounted scanline kernel with the half-resolution scene buffer.
fn link_atomic_histogram(out: &mut Vec<u8>, source: &str) -> Result<(), String> {
    let mut kernel = compute_kernel(source, "MainAtomicCS")
        .map_err(|e| format!("Find scanline histogram entry: {e}"))?;
    for (expression, access) in [
        (
            "InputTexture.Load(int3(TexelPos, 0)).rgb",
            "ReadPostProcessRGB(TexelPos.y*Input_ViewportSize.x+TexelPos.x)",
        ),
        ("View.OneOverPreExposure", "rcp(PostProcessPreExposure())"),
        // The unmasked permutation binds the system white texture.
        ("AdaptationWeightTexture(ScreenUV)", "1.0f"),
    ] {
        bind_histogram_access(&mut kernel, expression, access)
            .map_err(|e| format!("Bind scanline histogram: {e}"))?;
    }
    out.extend_from_slice(
        br#"
#define Input_ViewportMin uint2(0,0)
#define Input_ViewportSize ((PrimaryExtent+1u)/2u)
#define Input_ViewportMax Input_ViewportSize
#define Input_ViewportSizeInverse rcp(float2(Input_ViewportSize))
#define UNROLL_N(count) [unroll(count)]
#define USE_APPROX_ILLUMINANCE 0
#define USE_PRECALCULATED_LUMINANCE 0
#define USE_DEBUG_OUTPUT 0
"#,
    );
    out.extend_from_slice(kernel.as_bytes());
    out.push(b'\n');
    Ok(())
}

/// Preserve the original float4 conversion order while addressing pairs of structured words.
fn link_histogram_convert(out: &mut Vec<u8>, source: &str) -> Result<(), String> {
    let mut kernel = compute_kernel(source, "HistogramConvertCS")
        .map_err(|e| format!("Find histogram converter: {e}"))?;
    for channel in 0..4 {
        for (part, lane) in ["x", "y"].into_iter().enumerate() {
            let operand = format!(
                "HistogramScatter32Texture[uint2((index * 4 + {channel}) * 2 + {part}, 0)]"
            );
            let input = format!("ReflectionSceneColor[index*4+{channel}].{lane}");
            bind_histogram_access(&mut kernel, &operand, &input)
                .map_err(|e| format!("Bind histogram component {channel}.{lane}: {e}"))?;
        }
    }
    for (expression, access) in [
        ("void HistogramConvertCS(", "void ConvertExposureHistogram("),
        ("EyeAdaptationBuffer[0]", "PreviousExposureRecord()"),
        (
            "HistogramOutput[uint2(index, 0)] = Val * NormalizeFactor;",
            "WriteHistogramRecord(index,Val*NormalizeFactor);",
        ),
        (
            "HistogramOutput[uint2(index, 1)] = OldExposureScale;",
            "WriteHistogramRecord(16+index,OldExposureScale);",
        ),
    ] {
        bind_histogram_access(&mut kernel, expression, access)
            .map_err(|e| format!("Bind histogram output: {e}"))?;
    }
    out.extend_from_slice(kernel.as_bytes());
    out.push(b'\n');
    Ok(())
}

/// Resolve both atomic entry points against a single indexed shader source.
fn link_histogram_kernels(
    out: &mut Vec<u8>,
    bytes: &[u8],
    definitions: &FShaderDefinitions<'_>,
) -> Result<(), String> {
    let source =
        std::str::from_utf8(bytes).map_err(|e| format!("Decode histogram kernels: {e}"))?;
    link_histogram_gather(out, source, definitions)
        .map_err(|e| format!("Link gather stage: {e}"))?;
    link_atomic_histogram(out, source).map_err(|e| format!("Link atomic stage: {e}"))?;
    link_histogram_convert(out, source).map_err(|e| format!("Link conversion stage: {e}"))
}

/// Select the histogram and adaptation definitions from the mounted post-process sources.
pub fn eye_adaptation(
    common: &[u8],
    histogram: &[u8],
    adaptation: &[u8],
) -> Result<Vec<u8>, String> {
    let shared = FShaderDefinitions::parse(common)
        .map_err(|e| format!("Index histogram parameters: {e}"))?;
    let scatter =
        FShaderDefinitions::parse(histogram).map_err(|e| format!("Index atomic histogram: {e}"))?;
    let eye = FShaderDefinitions::parse(adaptation)
        .map_err(|e| format!("Index adaptation kernel: {e}"))?;
    let mut out = br#"
#define EyeAdaptation_LuminanceWeights XY01.xyz
#define EyeAdaptation_LuminanceMin exp2(ExposureLogRange.x)
#define EyeAdaptation_HistogramScale rcp(ExposureLogRange.y-ExposureLogRange.x)
#define EyeAdaptation_HistogramBias (-ExposureLogRange.x*EyeAdaptation_HistogramScale)
#define EyeAdaptation_BlackHistogramBucketInfluence XY01.w
#define EyeAdaptation_ExposureLowPercent ExposurePercentiles.x
#define EyeAdaptation_ExposureHighPercent ExposurePercentiles.y
#define EyeAdaptation_MinAverageLuminance ExposureLuminance.x
#define EyeAdaptation_MaxAverageLuminance ExposureLuminance.y
#define EyeAdaptation_ExposureSpeedUp AdaptationSpeed.x
#define EyeAdaptation_ExposureSpeedDown AdaptationSpeed.y
#define EyeAdaptation_ExponentialUpM XY2.x
#define EyeAdaptation_ExponentialDownM XY2.y
#define EyeAdaptation_StartDistance asfloat(MeterScene)
#define EyeAdaptation_ForceTarget float(DeferredPassMode!=0)
#define HISTOGRAM_SIZE 64
#define THREADGROUP_SIZE 64
#define THREADGROUP_SIZEX 64
#define HISTOGRAMS_PER_THREAD 1
#define DO_64BIT_ATOMICS 0
#define PerThreadGroupHistogramLDS32 HistogramCounts
#define COMPILER_SUPPORTS_WAVE_VOTE 1
#define PLATFORM_SUPPORTS_SM6_0_WAVE_OPERATIONS 1
#define ToScalarMemory(v) WaveReadLaneFirst(v)
#define WaveGetActiveLaneIndexLast() (WaveActiveCountBits(true)-1u)
#define EyeAdaptation_LuminanceMax ReflectionIntensity
#define EyeAdaptation_EV100ToExposureCompensationCurveLUTScaleBias float2(ReflectionMaxRoughness,ReflectionFadeLength)
#define EyeAdaptation_ExposureCompensationSettings ExposureCompensation()
#define EyeAdaptation_ExposureCompensationCurve 1.0f
#define EyeAdaptation_DeltaWorldTime ExposureDelta
#define BRANCH [branch]
#define UNROLL [unroll]
groupshared float SharedScratchMemory[THREADGROUP_SIZE];
groupshared float SharedScratchMemory2[THREADGROUP_SIZE];
"#.to_vec();
    shared
        .append(
            &mut out,
            &[
                ("CalculateEyeAdaptationLuminance", &["float3"]),
                ("ComputeHistogramPositionFromLogLuminance", &["float"]),
                ("ComputeHistogramPositionFromLuminance", &["float"]),
                ("ComputeLogLuminanceFromHistogramPosition", &["float"]),
                ("ExponentialAdaption", &["float"; 5]),
                ("LinearAdaption", &["float"; 4]),
                ("ComputeEyeAdaptation", &["float"; 3]),
            ],
        )
        .map_err(|e| format!("Link luminance and adaptation functions: {e}"))?;
    scatter
        .append(
            &mut out,
            &[
                ("PackFloatToUINT32", &["float"]),
                ("Unpack2UINT32ToFloat", &["uint"; 2]),
                (
                    "CalculateBucketsAndWeights",
                    &["float", "float", "float", "uint", "uint"],
                ),
            ],
        )
        .map_err(|e| format!("Link atomic bucket codec: {e}"))?;
    for (name, args) in [
        ("ClearLDS", &["uint"][..]),
        (
            "ScatterWeightsToLDS",
            &["uint", "uint", "float", "float", "float", "uint"][..],
        ),
    ] {
        out.push(b'\n');
        out.extend_from_slice(
            scatter
                .conditional(name, args)
                .map_err(|e| format!("Link histogram operation {name}: {e}"))?,
        );
    }
    link_histogram_kernels(&mut out, histogram, &scatter)
        .map_err(|e| format!("Bind mounted histogram: {e}"))?;
    out.push(b'\n');
    out.extend_from_slice(
        eye.conditional("ComputeGroupSum", &["uint", "float2"])
            .map_err(|e| format!("Link exposure wave sum: {e}"))?,
    );
    eye.append(
        &mut out,
        &[
            ("ComputeHistogramInclusivePrefixSum", &["uint", "float"]),
            (
                "ComputeAverageLuminanceWithoutOutlier",
                &["uint", "float", "float", "float"],
            ),
            ("ComputeEyeAdaptationExposure", &["uint", "float"]),
        ],
    )
    .map_err(|e| format!("Link exposure reduction: {e}"))?;
    out.extend_from_slice(b"\n");
    let state = eye
        .definition("EyeAdaptationCommon", Some(&["float", "float"]))
        .map_err(|e| format!("Find exposure scale function: {e}"))?;
    let state = std::str::from_utf8(state).map_err(|e| format!("Decode exposure function: {e}"))?;
    let sample = "Texture2DSampleLevel(EyeAdaptation_ExposureCompensationCurveLUT, EyeAdaptation_ExposureCompensationCurveSampler, float2(LUT_U, 0.5f), 0).x";
    if !state.contains(sample) {
        return Err("Exposure compensation lookup changed".into());
    }
    let body = state.replacen(sample, "ExposureCurveSample(LUT_U)", 1);
    out.extend_from_slice(body.as_bytes());
    out.push(b'\n');
    for line in std::str::from_utf8(&out)
        .map_err(|e| format!("Read exposure bindings: {e}"))?
        .lines()
        .filter_map(|line| line.strip_prefix("#define "))
        .filter_map(|definition| definition.split([' ', '(']).next())
        .map(str::to_owned)
        .collect::<Vec<_>>()
    {
        out.extend_from_slice(format!("#undef {line}\n").as_bytes());
    }
    Ok(out)
}

/// Link the mounted two-word feedback kernels against a shared structured UAV.
pub fn lumen_feedback_compaction(hash: &[u8], compaction: &[u8]) -> Result<Vec<u8>, String> {
    let functions = FShaderDefinitions::parse(hash)
        .map_err(|e| format!("Index feedback hash operations: {e}"))?;
    let mut output = Vec::new();
    functions
        .append(
            &mut output,
            &[("MurmurMix", &["uint"]), ("MurmurAdd", &["uint", "uint"])],
        )
        .map_err(|e| format!("Link feedback hash operations: {e}"))?;
    let source =
        std::str::from_utf8(compaction).map_err(|e| format!("Decode feedback compaction: {e}"))?;
    let start = source
        .find("uint GetHashKey(")
        .ok_or("Missing feedback hash selection")?;
    let mut body = source[start..].to_owned();
    for (binding, address) in [
        (
            "RWHashTableKeys[Index]",
            "SceneOutput[FeedbackTableStart+Index].x",
        ),
        (
            "RWHashTableElementIndices[HashTableIndex]",
            "SceneOutput[FeedbackIndicesStart+HashTableIndex].x",
        ),
        (
            "RWHashTableElementCounts[HashTableIndex]",
            "SceneOutput[FeedbackTableStart+HashTableIndex].y",
        ),
        (
            "HashTableElementIndices[HashTableIndex]",
            "SceneOutput[FeedbackIndicesStart+HashTableIndex].x",
        ),
        (
            "HashTableElementCounts[HashTableIndex]",
            "SceneOutput[FeedbackTableStart+HashTableIndex].y",
        ),
        (
            "FeedbackBufferAllocator[0]",
            "min(SceneOutput[FeedbackInputStart].x,FeedbackBufferSize)",
        ),
        (
            "FeedbackBuffer[ElementIndex]",
            "SceneOutput[FeedbackInputStart+1+ElementIndex]",
        ),
        (
            "RWCompactedFeedbackBuffer[0]",
            "SceneOutput[FeedbackOutputStart]",
        ),
        (
            "RWCompactedFeedbackBuffer[WriteOffset]",
            "SceneOutput[FeedbackOutputStart+WriteOffset]",
        ),
        (
            "[numthreads(THREADGROUP_SIZE, 1, 1)]",
            "[RootSignature(DEFERRED_ROOT)]\n[numthreads(64,1,1)]",
        ),
    ] {
        if !body.contains(binding) {
            return Err(format!("Unresolved feedback binding {binding}"));
        }
        body = body.replace(binding, address);
    }
    output.extend_from_slice(
        br#"
#define FeedbackType uint2
#define FeedbackInputStart asuint(ExposureLogRange.x)
#define FeedbackBufferSize asuint(ExposureLogRange.y)
#define FeedbackTableStart asuint(ExposurePercentiles.x)
#define HashTableSize asuint(ExposurePercentiles.y)
#define HashTableIndexWrapMask (HashTableSize-1u)
#define FeedbackIndicesStart (FeedbackTableStart+HashTableSize)
#define FeedbackOutputStart (FeedbackIndicesStart+HashTableSize)
#define CompactedFeedbackBufferSize asuint(ExposureLuminance.x)
#define CompactedFeedbackCountShiftBits 16u
#define LOOP [loop]

// Clear the hash slots and compacted allocation without disturbing the input queue.
[RootSignature(DEFERRED_ROOT)]
[numthreads(64,1,1)]
void ClearFeedbackHashTableCS(uint3 id:SV_DispatchThreadID)
{
    if(id.x<HashTableSize)
    {
        SceneOutput[FeedbackTableStart+id.x]=0;
        SceneOutput[FeedbackIndicesStart+id.x]=0;
    }
    if(id.x<CompactedFeedbackBufferSize)SceneOutput[FeedbackOutputStart+id.x]=0;
}
"#,
    );
    output.extend_from_slice(body.as_bytes());
    output.extend_from_slice(
        br#"
#undef LOOP
#undef FeedbackType
#undef FeedbackInputStart
#undef FeedbackBufferSize
#undef FeedbackTableStart
#undef HashTableSize
#undef HashTableIndexWrapMask
#undef FeedbackIndicesStart
#undef FeedbackOutputStart
#undef CompactedFeedbackBufferSize
#undef CompactedFeedbackCountShiftBits
"#,
    );
    Ok(output)
}

/// Link the mounted hierarchical traversal with the packed closest-depth levels.
pub fn lumen_hzb_tracing(common: &[u8], traversal: &[u8]) -> Result<Vec<u8>, String> {
    let definitions = FShaderDefinitions::parse(common)
        .map_err(|e| format!("Index HZB intersection routines: {e}"))?;
    let mut output = Vec::new();
    definitions
        .append(
            &mut output,
            &[(
                "LineBoxIntersect",
                &["float3", "float3", "float3", "float3"],
            )],
        )
        .map_err(|e| format!("Link screen ray clipping: {e}"))?;
    let source = std::str::from_utf8(traversal)
        .map_err(|e| format!("Decode hierarchical traversal: {e}"))?;
    let start = source
        .find("void TraceHZB(")
        .ok_or("Missing hierarchical ray entry")?;
    let mut body = source[start..].to_owned();
    for (name, replacement) in [
        ("Texture2D InSceneDepthTexture,", ""),
        ("Texture2D InClosestHZBTexture,", ""),
        (
            "View.TranslatedWorldToClip",
            "ScreenTranslatedWorldToClip()",
        ),
        (
            "View.TranslatedWorldToView",
            "ScreenTranslatedWorldToView()",
        ),
        (
            "InSceneDepthTexture.SampleLevel(GlobalPointClampedSampler,",
            "ScreenPointDepth(",
        ),
        (
            "InSceneDepthTexture.SampleLevel(GlobalBilinearClampedSampler,",
            "ScreenFilteredDepth(",
        ),
        (
            "InClosestHZBTexture.SampleLevel(GlobalPointClampedSampler,",
            "ScreenClosestHZB(",
        ),
        ("ConvertFromDeviceZ(", "ScreenLinearDepth("),
    ] {
        if !body.contains(name) {
            return Err(format!("Missing HZB view binding {name}"));
        }
        body = body.replace(name, replacement);
    }
    output.extend_from_slice(b"\n#define HZB_TRACE_INCLUDE_FULL_RES_DEPTH 1\n#define HZB_TRACE_USE_BILINEAR_SAMPLED_DEPTH 0\n#define TERMINATE_ON_LOW_OCCUPANCY 0\n");
    output.extend_from_slice(body.as_bytes());
    output.extend_from_slice(b"\n#undef HZB_TRACE_INCLUDE_FULL_RES_DEPTH\n#undef HZB_TRACE_USE_BILINEAR_SAMPLED_DEPTH\n#undef TERMINATE_ON_LOW_OCCUPANCY\n");
    Ok(output)
}

/// Bind the upstream feedback stores to disjoint ranges of the reflection trace UAV.
fn bind_surface_feedback(source: &str) -> Result<String, String> {
    let mut result = source.replace("LumenCardScene.", "Surface_");
    for (name, target) in [
        (
            "RWSurfaceCacheFeedbackBufferAllocator[0]",
            "SceneOutput[SurfaceFeedbackStart].x",
        ),
        (
            "RWSurfaceCacheFeedbackBuffer[WriteOffset]",
            "SceneOutput[SurfaceFeedbackStart + 1 + WriteOffset]",
        ),
        (
            "RWCardPageHighResLastUsedBuffer[CardSampleAccumulator.CardSample.CardPageIndex]",
            "SceneOutput[SurfaceFeedbackStart + 1 + SurfaceCacheFeedbackBufferSize + CardSampleAccumulator.CardSample.CardPageIndex].x",
        ),
    ] {
        if !result.contains(name) {
            return Err(format!("Missing mounted surface feedback binding {name}"));
        }
        result = result.replace(name, target);
    }
    Ok(result)
}

/// Import the mounted ray cone operations without including unrelated ray tracing bindings.
pub fn lumen_ray_cone(output: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    let source =
        std::str::from_utf8(bytes).map_err(|e| format!("Decode ray cone operations: {e}"))?;
    let start = source
        .find("struct FRayCone")
        .ok_or("Missing ray cone type")?;
    if !source[start..].contains("FRayCone PropagateRayCone(") {
        return Err("Missing ray cone propagation".into());
    }
    output.push(b'\n');
    output.extend_from_slice(&source.as_bytes()[start..]);
    output.push(b'\n');
    Ok(())
}

/// Link card accessors and visibility-weighted sampling for locked and feedback-driven pages.
pub fn lumen_surface_sampling(
    cards: &str,
    sampling: &str,
    surface: &[u8],
    tiles: &[u8],
    quantization: &[u8],
    boost: &[u8],
) -> Result<Vec<u8>, String> {
    let mut result = br#"
Texture2D DepthAtlas : register(t20);
Texture2D AlbedoAtlas : register(t21);
Texture2D NormalAtlas : register(t22);
Texture2D EmissiveAtlas : register(t23);
StructuredBuffer<float4> Surface_CardData : register(t24);
StructuredBuffer<float4> Surface_MeshCardsData : register(t25);
ByteAddressBuffer Surface_PageTableBuffer : register(t26);
ByteAddressBuffer Surface_SceneInstanceIndexToMeshCardsIndexBuffer : register(t27);
ByteAddressBuffer PrimitiveInstanceOffsets : register(t28);
#ifndef UE_GLOBAL_POINT_SAMPLER
#define UE_GLOBAL_POINT_SAMPLER 1
SamplerState GlobalPointClampedSampler : register(s1);
#endif
static float2 Surface_PhysicalAtlasSize;
static float2 Surface_InvPhysicalAtlasSize;
static uint Surface_NumCards;
static uint Surface_NumMeshCards;
static const float OneOverCachedLightingPreExposure=16.0f;
#define MakeDFVector3(high,low) ((high)+(low))
#define DFHackToFloat(value) (value)
#define USE_LUMEN_CARD_DATA_BUFFER 0
#define SURFACE_CACHE_FEEDBACK 1
#define SURFACE_CACHE_HIGH_RES_PAGES 1
static const uint SurfaceCacheFeedbackBufferTileWrapMask = 15;
static const float SurfaceCacheFeedbackResLevelBias = -0.5f;
static uint SurfaceCacheFeedbackBufferSize = 0;
static uint SurfaceFeedbackStart = 0;
static uint2 SurfaceCacheFeedbackBufferTileJitter = 0;
static uint SurfaceCacheUpdateFrameIndex = 0;
static uint2 SurfaceTraceCoord = 0;
static bool SurfaceHighResolution = false;
#define ENABLE_VISUALIZE_MODE 0
Texture2D FinalLightingAtlas : register(t29);
Texture2D DirectLightingAtlas : register(t30);
Texture2D IndirectLightingAtlas : register(t34);

"#
    .to_vec();
    FShaderDefinitions::parse(surface)
        .map_err(|e| format!("Parse Lumen surface data: {e}"))?
        .append(&mut result, &[("IsSurfaceCacheDepthValid", &["float"])])
        .map_err(|e| format!("Bind surface cache depth predicate: {e}"))?;
    let cards = cards.replace("LumenCardScene.", "Surface_");
    for (start, end) in [
        ("#define CARD_TILE_SIZE", "struct FLumenCardPageData"),
        (
            "#define LUMEN_MESH_CARDS_DATA_STRIDE",
            "#define LUMEN_HEIGHTFIELD_DATA_STRIDE",
        ),
        (
            "float2 SamplePositonToCardUV(",
            "struct FLumenSceneDebugData",
        ),
    ] {
        result.push(b'\n');
        group(&mut result, &cards, start, end)
            .map_err(|e| format!("Link Lumen accessor {start}: {e}"))?;
    }
    lumen_card_lighting(&mut result, &cards, surface, tiles, quantization, boost)
        .map_err(|e| format!("Link card lighting functions: {e}"))?;
    let start = sampling
        .find("struct FLumenCardSample")
        .ok_or("Missing surface cache sampling definitions")?;
    if !sampling[start..].contains("FSurfaceCacheSample EvaluateRayHitFromSurfaceCache(") {
        return Err("Missing hardware surface cache entry".into());
    }
    result.push(b'\n');
    let sampling = bind_surface_feedback(&sampling[start..])
        .map_err(|e| format!("Map feedback stores: {e}"))?;
    result.extend_from_slice(sampling.as_bytes());
    result.extend_from_slice(br#"
#undef DFHackToFloat
#undef MakeDFVector3
// Read the dimensions of the resident table views before indexing an instance.
bool ReadCardRadiance(uint primitive,uint localInstance,float3 position,float3 normal,float radius,out float3 emission)
{
    emission=0;
    uint bytes;
    PrimitiveInstanceOffsets.GetDimensions(bytes);
    if(primitive>=bytes/4 || localInstance==0xffffffffu)return false;
    uint firstInstance=PrimitiveInstanceOffsets.Load(4*primitive);
    if(firstInstance==0xffffffffu)return false;
    firstInstance&=0x3fffffffu;
    uint instance=firstInstance+localInstance;
    if(instance<firstInstance)return false;
    Surface_SceneInstanceIndexToMeshCardsIndexBuffer.GetDimensions(bytes);
    if(instance>=bytes/4)return false;
    uint mesh=GetMeshCardsIndexFromSceneInstanceIndex(instance);
    uint rows,stride,width,height;
    Surface_MeshCardsData.GetDimensions(rows,stride);
    Surface_NumMeshCards=rows/LUMEN_MESH_CARDS_DATA_STRIDE;
    if(mesh>=Surface_NumMeshCards)return false;
    Surface_CardData.GetDimensions(rows,stride);
    Surface_NumCards=rows/LUMEN_CARD_DATA_STRIDE;
    DepthAtlas.GetDimensions(width,height);
    if(width==0 || height==0)return false;
    Surface_PhysicalAtlasSize=float2(width,height);
    Surface_InvPhysicalAtlasSize=rcp(Surface_PhysicalAtlasSize);

    FSurfaceCacheSample sampleData=EvaluateRayHitFromSurfaceCache(SurfaceTraceCoord,mesh,position,normal,radius,10.0f,SurfaceHighResolution);
    emission=sampleData.Radiance;
    return sampleData.bValid;
}
"#);
    Ok(result)
}

/// Keep the native layer branches for DXC while binding the four capture inputs explicitly.
pub fn lumen_card_copy(pass: &str, sampling: &str, depth: &[u8]) -> Result<Vec<u8>, String> {
    let mut result = br#"
#define TS_FN(Name) Name
#define TS_VECTOR4 float4
#define TS_TEXTURE2D Texture2D
#define MaterialFloat float
Texture2D SourceAlbedoAtlas : register(t0);
Texture2D SourceNormalAtlas : register(t1);
Texture2D SourceEmissiveAtlas : register(t2);
Texture2D SourceDepthAtlas : register(t3);
SamplerState GlobalPointClampedSampler : register(s0);
"#
    .to_vec();
    group(
        &mut result,
        sampling,
        "TS_VECTOR4 TS_FN(Texture2DSampleLevel)",
        "TS_VECTOR4 TS_FN(Texture2DSampleBias)",
    )
    .map_err(|e| format!("Link card point sampling: {e}"))?;
    FShaderDefinitions::parse(depth)
        .map_err(|e| format!("Parse surface depth: {e}"))?
        .append(
            &mut result,
            &[("EncodeSurfaceCacheDepth", &["float", "bool"])],
        )
        .map_err(|e| format!("Link valid depth encoding: {e}"))?;
    result.push(b'\n');
    group(
        &mut result,
        pass,
        "#define SURFACE_LAYER_DEPTH",
        "Buffer<uint4> SourceCardData;",
    )
    .map_err(|e| format!("Isolate Lumen card layer entry: {e}"))?;
    Ok(result)
}

/// Link the native probe depth codec, directional offset and priority calculation.
pub fn lumen_radiance_cache(
    interpolation: &[u8],
    tracing: &[u8],
    update: &[u8],
) -> Result<Vec<u8>, String> {
    let interpolation = FShaderDefinitions::parse(interpolation)
        .map_err(|e| format!("Parse probe interpolation: {e}"))?;
    let mut output = interpolation
        .structure("FProbeDepth")
        .map_err(|e| format!("Link probe depth payload: {e}"))?
        .to_vec();
    interpolation
        .append(
            &mut output,
            &[
                ("InitProbeDepth", &["float", "bool", "bool", "bool"]),
                ("EncodeProbeDepth", &["FProbeDepth"]),
                ("DecodeProbeDepth", &["uint"]),
            ],
        )
        .map_err(|e| format!("Link depth atlas encoding: {e}"))?;
    let tracing = FShaderDefinitions::parse(tracing)
        .map_err(|e| format!("Parse radiance trace lattice: {e}"))?;
    output.push(b'\n');
    output.extend_from_slice(
        tracing
            .conditional(
                "GetProbeTraceTexelOffset",
                &["uint2", "uint", "uint", "uint"],
            )
            .map_err(|e| format!("Link probe texel offset: {e}"))?,
    );
    // The host stores zero as the never-traced frame and starts frame numbering at one.
    output.extend_from_slice(b"\n#undef JITTER_TRACE_DIRECTION\n#define PROBE_FRAME_INDEX_NEVER_TRACED 0u\n#define PRIORITY_HISTOGRAM_SIZE CacheBuckets\n");
    let update =
        FShaderDefinitions::parse(update).map_err(|e| format!("Parse probe scheduling: {e}"))?;
    update
        .append(
            &mut output,
            &[("GetPriorityBucketIndex", &["uint", "uint", "uint"])],
        )
        .map_err(|e| format!("Link probe scheduling priority: {e}"))?;
    output.extend_from_slice(
        b"\n#undef PROBE_FRAME_INDEX_NEVER_TRACED\n#undef PRIORITY_HISTOGRAM_SIZE\n",
    );
    Ok(output)
}

/// Resolve the engine's block gather and color compression libraries from the shader mount.
fn link_bcn_library(
    output: &mut Vec<u8>,
    read: impl Fn(&str) -> Result<String, String>,
    gather: bool,
) -> Result<(), String> {
    let gamma = read("/Engine/Private/GammaCorrectionCommon.ush")
        .map_err(|e| format!("Read BC color transfer: {e}"))?;
    let common =
        read("/Engine/Private/Common.ush").map_err(|e| format!("Read BC endpoint helpers: {e}"))?;
    group(
        output,
        &common,
        "#define SwapGeneric(T)",
        "SwapGeneric(float4)",
    )
    .map_err(|e| format!("Link BC6H endpoint exchange: {e}"))?;
    let encoder = read("/Engine/Private/BCCompressionCommon.ush")
        .map_err(|e| format!("Read BC block encoders: {e}"))?;
    output.extend_from_slice(b"#define PLATFORM_PREFER_SRGB_BRANCH 1\n");
    group(
        output,
        &gamma,
        "half3 LinearToSrgbBranchless(",
        "half3 sRGBToLinear(",
    )
    .map_err(|e| format!("Link BC transfer functions: {e}"))?;
    let start = encoder
        .find("#ifndef BCN_COMPRESS_QUALITY")
        .ok_or("No native BC quality policy")?;
    output.extend_from_slice(&encoder.as_bytes()[start..]);
    output.push(b'\n');
    if gather {
        let blocks = read("/Engine/Private/BlockCompressionCommon.ush")
            .map_err(|e| format!("Read native block gathers: {e}"))?;
        let start = blocks
            .find("#ifndef BLOCK_COMPRESS_SRC_TEXTURE_ARRAY")
            .ok_or("Missing block texture policy")?;
        output.extend_from_slice(&blocks.as_bytes()[start..]);
        output.push(b'\n');
    }
    Ok(())
}

/// Preserve the mounted compression entry and bind one 128-bit output per physical block.
pub fn lumen_compressed_atlas(
    pass: &str,
    clear: bool,
    read: impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    link_bcn_library(&mut output, read, !clear)
        .map_err(|e| format!("Link surface block compression: {e}"))?;
    output.extend_from_slice(b"RWTexture2D<uint4> RWAtlasBlock4 : register(u0);\n");
    group(
        &mut output,
        pass,
        "#define SURFACE_LAYER_DEPTH",
        "void LumenCardCopyPS(",
    )
    .map_err(|e| format!("Resolve native layer indices: {e}"))?;
    if clear {
        output.extend_from_slice(
            br#"
cbuffer ClearParameters : register(b0) {
    float3 ClearValue;
    uint2 OutputAtlasSize;
};
"#,
        );
        let (_, body) = pass
            .split_once("#ifdef ClearCompressedAtlasCS")
            .ok_or("Missing surface clear permutation")?;
        let (kernel, _) = body
            .split_once("uint DilationTileDataOffset;")
            .ok_or("Missing end of compressed clear pass")?;
        let kernel = kernel
            .trim_end()
            .strip_suffix("#endif")
            .ok_or("Unterminated compressed clear pass")?;
        let entry = kernel
            .find("[numthreads(")
            .ok_or("Missing clear group size")?;
        output.extend_from_slice(&kernel.as_bytes()[entry..]);
    } else {
        output.extend_from_slice(
            br#"
Texture2D SourceAlbedoAtlas : register(t0);
Texture2D SourceNormalAtlas : register(t1);
Texture2D SourceEmissiveAtlas : register(t2);
SamplerState GlobalPointClampedSampler : register(s0);
cbuffer CaptureParameters : register(b0) {
    float2 OneOverSourceAtlasSize;
};
"#,
        );
        group(
            &mut output,
            pass,
            "void LumenCardCopyPS(",
            "Buffer<uint4> SourceCardData;",
        )
        .map_err(|e| format!("Link compressed material copy: {e}"))?;
    }
    Ok(output)
}

/// Retain the original masked entry and reachable SDR, HDR and color conversion definitions.
pub fn masked_element(
    source: &[u8],
    read: impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<u8>, String> {
    let source = std::str::from_utf8(source).map_err(|e| format!("Masked shader text: {e}"))?;
    let mut out = Vec::new();
    let common = read("/Engine/Private/Common.ush").map_err(|e| format!("Color output: {e}"))?;
    let output = common
        .lines()
        .find(|s| s.trim_start().starts_with("#define RETURN_COLOR("))
        .ok_or("Missing output macro")?;
    out.extend_from_slice(output.as_bytes());
    out.push(b'\n');
    let aces =
        read("/Engine/Private/ACES/ACESCommon.ush").map_err(|e| format!("ACES constants: {e}"))?;
    group(
        &mut out,
        &aces,
        "#define WhiteStandard",
        "static const float3x3 D60_2_D65_CAT",
    )
    .map_err(|e| format!("Color transforms: {e}"))?;
    let tone =
        read("/Engine/Private/TonemapCommon.ush").map_err(|e| format!("Output gamut: {e}"))?;
    for line in tone
        .lines()
        .filter(|l| l.starts_with("#define TONEMAPPER_GAMUT_"))
    {
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
    group(
        &mut out,
        &tone,
        "WhiteStandard GetWhiteStandard(",
        "float3x3 RGBtoXYZMatrix(",
    )
    .map_err(|e| format!("Gamut tables: {e}"))?;
    group(
        &mut out,
        &tone,
        "float3x3 sRGBToOutputGamutMatrix(",
        "static const int UE_ACES_EOTF",
    )
    .map_err(|e| format!("Gamut conversion: {e}"))?;
    let gamma = read("/Engine/Private/GammaCorrectionCommon.ush")
        .map_err(|e| format!("Gamma functions: {e}"))?;
    let start = gamma
        .find("half3 LinearToSrgbBranchless(")
        .ok_or("Missing sRGB conversion")?;
    let end = gamma[start..]
        .find("half3 ApplyGammaCorrection(")
        .ok_or("Missing gamma correction")?
        + start;
    let close = gamma[end..].find('}').ok_or("Unclosed gamma function")? + end;
    out.extend_from_slice(&gamma.as_bytes()[start..=close]);
    out.push(b'\n');
    for line in gamma
        .lines()
        .filter(|s| s.starts_with("static const float UE_"))
    {
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
    for entry in ["LinearToST2084Normalized", "LinearToST2084"] {
        out.extend_from_slice(
            standalone_entry(gamma.as_bytes(), entry)
                .map_err(|e| format!("PQ conversion {entry}: {e}"))?,
        );
        out.push(b'\n');
    }
    let color =
        read("/Engine/Private/ColorUtils.ush").map_err(|e| format!("Color channels: {e}"))?;
    group(
        &mut out,
        &color,
        "void ReplicateChannel(",
        "float3 YuvToRgb(",
    )
    .map_err(|e| format!("Replication: {e}"))?;
    for (first, last) in [
        (
            "Texture2D InTexture;",
            "float3 SimpleElementFrameBufferBlendOp(",
        ),
        ("float4 SimpleElementEncodeFor32BPPHDR(", "void Main("),
        ("half Gamma;", "void GammaMain("),
        ("float ClipRef;", "float SmoothWidth;"),
    ] {
        group(&mut out, source, first, last).map_err(|e| format!("Masked stage: {e}"))?;
    }
    Ok(out)
}

/// Bind resource declarations without rewriting reads inside the mounted functions.
fn bind_history_resources(body: &mut String, bindings: &[(&str, &str)]) -> Result<(), String> {
    for &(name, register) in bindings {
        let declaration = format!(" {name};");
        if !body.contains(&declaration) {
            return Err(format!("Missing card lighting resource {name}"));
        }
        *body = body.replacen(&declaration, &format!(" {name} : register({register});"), 1);
    }
    Ok(())
}

/// Share the mounted tile codec across the compute and raster stages.
fn history_tile_codec(out: &mut Vec<u8>, source: &str, compute: bool) -> Result<(), String> {
    let mut tile = source.to_owned();
    bind_history_resources(
        &mut tile,
        &[
            ("TileShadowDownsampleFactorAtlasForResampling", "t5"),
            (
                "RWTileShadowDownsampleFactorAtlas",
                if compute { "u3" } else { "u4" },
            ),
        ],
    )
    .map_err(|e| format!("Bind tile masks: {e}"))?;
    for (start, end) in [
        (
            "#define LUMEN_CARD_TILE_SHADOW_DOWNSAMPLE_FACTOR_DWORDS ",
            "Buffer<uint> TileShadowDownsampleFactorAtlas;",
        ),
        (
            "struct FTileShadowDownsampleFactor",
            "float3 GetLumenCardTileShadowDownsampleFactorVisualizationColor(",
        ),
        (
            "RWBuffer<uint4> RWTileShadowDownsampleFactorAtlas",
            "void SetLumenCardTileShadowDownsampleFactorForLight(",
        ),
    ] {
        group(out, &tile, start, end)
            .map_err(|e| format!("Load shadow tile codec at {start}: {e}"))?;
    }
    Ok(())
}

/// Link the previous frame's virtual-to-physical address walk against an immutable table.
fn history_addressing(out: &mut Vec<u8>, cards: &str, sampling: &str) -> Result<(), String> {
    out.extend_from_slice(
        br#"
#define Texture2DSampleLevel(tex,samp,coord,lod) tex.SampleLevel(samp,coord,lod)
#define BitFieldExtractU32(v,b,o) (((v)>>(o))&((1u<<(b))-1u))
#define MakeDFVector3(high,low) ((high)+(low))
#define DFHackToFloat(value) (value)
#define USE_LUMEN_CARD_DATA_BUFFER 0
#define LUMEN_INVALID_CARD_INDEX 0xffffffffu
#if WAVE_OP_WAVE_SIZE > 0
#define COMPILER_SUPPORTS_WAVE_SIZE 1
#define WAVESIZE(size) [WaveSize(size)]
#endif
#define SURFACE_CACHE_FEEDBACK 0
StructuredBuffer<float4> Surface_CardData : register(t0);
ByteAddressBuffer Surface_PageTableBuffer : register(t1);
#if MATERIAL_CARD_RESAMPLE
Texture2D SourceDepthAtlas : register(t2);
Texture2D SourceAlbedoAtlas : register(t3);
Texture2D SourceNormalAtlas : register(t4);
Texture2D SourceEmissiveAtlas : register(t5);
Buffer<uint4> SourceCardData : register(t6);
SamplerState GlobalPointClampedSampler : register(s0);
#else
Texture2D DirectLightingAtlas : register(t2);
Texture2D IndirectLightingAtlas : register(t3);
Texture2D<unorm float> RadiosityNumFramesAccumulatedAtlas : register(t4);
SamplerState GlobalBilinearClampedSampler : register(s0);
#endif
cbuffer History : register(b0) {
    float2 Surface_PhysicalAtlasSize;
    float2 Surface_InvPhysicalAtlasSize;
    uint CardCaptureAtlasWidthInTiles;
};
"#,
    );
    let card = cards.replace("LumenCardScene.", "Surface_");
    for (start, end) in [
        ("#define CARD_TILE_SIZE", "struct FLumenCardPageData"),
        ("float3 GetCardLocalPosition(", "void GetCardLocalBBox("),
        (
            "float2 SamplePositonToCardUV(",
            "uint GetMeshCardsIndexFromSceneInstanceIndex(",
        ),
    ] {
        group(out, &card, start, end)
            .map_err(|e| format!("Load previous card addressing at {start}: {e}"))?;
    }
    group(
        out,
        &sampling.replace("LumenCardScene.", "Surface_"),
        "struct FLumenCardSample",
        "struct FCardSampleAccumulator",
    )
    .map_err(|e| format!("Load previous mip lookup: {e}"))
}

/// Link material history against the same previous-frame card lookup as lighting history.
pub fn lumen_card_resample(
    pass: &str,
    read: impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<u8>, String> {
    let cards = read("/Engine/Private/Lumen/LumenCardCommon.ush")
        .map_err(|e| format!("Load card geometry: {e}"))?;
    let sampling = read("/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCacheSampling.ush")
        .map_err(|e| format!("Load surface sampling: {e}"))?;
    let codec = read("/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCache.ush")
        .map_err(|e| format!("Load surface depth: {e}"))?;
    let mut out = b"#define MATERIAL_CARD_RESAMPLE 1\n".to_vec();
    history_addressing(&mut out, &cards, &sampling)
        .map_err(|e| format!("Resolve old card coordinates: {e}"))?;
    group(
        &mut out,
        &codec,
        "bool IsSurfaceCacheDepthValid(",
        "float3 DecodeSurfaceCacheCardSpaceNormal(",
    )
    .map_err(|e| format!("Link card depth validation: {e}"))?;
    group(
        &mut out,
        &sampling,
        "float3 SampleSurfaceCacheAtlas(",
        "void SampleLumenCard(",
    )
    .map_err(|e| format!("Link depth-weighted card sampling: {e}"))?;
    group(
        &mut out,
        pass,
        "void LumenCardResamplePS(",
        "#ifdef ClearCompressedAtlasCS",
    )
    .map_err(|e| format!("Link card reprojection entry: {e}"))?;
    Ok(out)
}

/// Keep the native thread group reduction intact even on adapters without wave size control.
fn history_resample(out: &mut Vec<u8>, source: &str) -> Result<(), String> {
    let first = source
        .find("Buffer<uint> NewCardTileResampleData;")
        .ok_or("Missing resample tile stream")?;
    let (kernel, _) = source[first..]
        .split_once("RWTexture2D<UNORM float> RWRadiosityNumFramesAccumulatedAtlas;")
        .ok_or("Missing lighting publication boundary")?;
    let mut kernel = kernel
        .trim_end()
        .strip_suffix("#endif")
        .ok_or("Unterminated resample permutation")?
        .replace("LumenCardScene.", "Surface_")
        .replace("uint CardCaptureAtlasWidthInTiles;", "");
    bind_history_resources(
        &mut kernel,
        &[
            ("RectCoordBuffer", "t6"),
            ("NewCardPageResampleData", "t7"),
            ("NewCardTileResampleData", "t8"),
            ("RWDirectLightingCardCaptureAtlas", "u0"),
            ("RWRadiosityCardCaptureAtlas", "u1"),
            ("RWRadiosityNumFramesAccumulatedCardCaptureAtlas", "u2"),
        ],
    )
    .map_err(|e| format!("Bind capture resampling: {e}"))?;
    out.extend_from_slice(kernel.as_bytes());
    Ok(())
}

/// Publish resampled lighting using the captured material and the native diffuse operator.
fn history_publish(
    out: &mut Vec<u8>,
    source: &str,
    cards: &str,
    data: &str,
    boost: &str,
) -> Result<(), String> {
    group(
        out,
        cards,
        "#define CARD_TILE_SIZE",
        "struct FLumenCardData",
    )
    .map_err(|e| format!("Resolve lighting tile size: {e}"))?;
    out.extend_from_slice(
        br#"
#define PI 3.14159265358979323846f
SamplerState GlobalPointClampedSampler : register(s0);
cbuffer History : register(b0) {
    uint2 CardCaptureAtlasSizeInTiles;
    uint OutputAtlasWidthInTiles;
    float DiffuseColorBoost;
};
"#,
    );
    link_card_diffuse(out, boost).map_err(|e| format!("Link history diffuse boost: {e}"))?;
    group(
        out,
        data,
        "float3 DecodeSurfaceCacheAlbedo(",
        "struct FLumenSurfaceCacheData",
    )
    .map_err(|e| format!("Resolve final card lighting: {e}"))?;
    let first = source
        .find("RWTexture2D<UNORM float> RWRadiosityNumFramesAccumulatedAtlas;")
        .ok_or("Missing history output texture")?;
    let mut pixel = source[first..]
        .replace("uint2 CardCaptureAtlasSizeInTiles;", "")
        .replace("uint OutputAtlasWidthInTiles;", "");
    bind_history_resources(
        &mut pixel,
        &[
            ("AlbedoCardCaptureAtlas", "t0"),
            ("EmissiveCardCaptureAtlas", "t1"),
            ("DirectLightingCardCaptureAtlas", "t2"),
            ("RadiosityCardCaptureAtlas", "t3"),
            ("RadiosityNumFramesAccumulatedCardCaptureAtlas", "t4"),
            ("RWRadiosityNumFramesAccumulatedAtlas", "u3"),
        ],
    )
    .map_err(|e| format!("Bind lighting publication: {e}"))?;
    out.extend_from_slice(pixel.as_bytes());
    Ok(())
}

/// Resolve the native lighting history entry points from the external shader mount.
pub fn lumen_card_history(
    source: &str,
    entry: &str,
    read: impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<u8>, String> {
    let load = |file: &str| {
        read(&format!("/Engine/Private/Lumen/{file}"))
            .map_err(|e| format!("Read card lighting dependency {file}: {e}"))
    };
    let compute = match entry {
        "ResampleLightingHistoryToCardCaptureAtlasCS" => true,
        "CopyCardCaptureLightingToAtlasPS" => false,
        _ => return Err(format!("Unsupported card history stage {entry}")),
    };
    let mut out = b"#define UNORM unorm\n".to_vec();
    let cards = load("LumenCardCommon.ush").map_err(|e| format!("Read card layout: {e}"))?;
    let tile = load("LumenCardTileShadowDownsampleFactor.ush")
        .map_err(|e| format!("Read tile mask codec: {e}"))?;
    history_tile_codec(&mut out, &tile, compute)
        .map_err(|e| format!("Link {entry} tile metadata: {e}"))?;
    if compute {
        let sampling = load("SurfaceCache/LumenSurfaceCacheSampling.ush")
            .map_err(|e| format!("Read surface sampling: {e}"))?;
        history_addressing(&mut out, &cards, &sampling)
            .map_err(|e| format!("Link history page lookup: {e}"))?;
        history_resample(&mut out, source).map_err(|e| format!("Link capture kernel: {e}"))?;
    } else {
        let data = load("SurfaceCache/LumenSurfaceCache.ush")
            .map_err(|e| format!("Read material codec: {e}"))?;
        let boost =
            load("LumenDiffuseColorBoost.ush").map_err(|e| format!("Read diffuse boost: {e}"))?;
        history_publish(&mut out, source, &cards, &data, &boost)
            .map_err(|e| format!("Link history raster pass: {e}"))?;
    }
    Ok(out)
}

/// Use one diffuse and finite-color implementation for direct lighting and recaptured pages.
fn link_card_diffuse(out: &mut Vec<u8>, boost: &str) -> Result<(), String> {
    out.extend_from_slice(
        br#"
#define Texture2DSampleLevel(tex,samp,coord,lod) tex.SampleLevel(samp,coord,lod)
#define length2(v) dot(v,v)
#define Luminance(v) dot(v,float3(0.2126390059f,0.7151686788f,0.0721923154f))
// Match the finite color domain before storing a persistent cache entry.
float3 CardFiniteColor(float3 c)
{
    return float3(isfinite(c.x)?c.x:0,isfinite(c.y)?c.y:0,isfinite(c.z)?c.z:0);
}
#define MakeFinite(v) CardFiniteColor(v)
"#,
    );
    let diffuse = boost
        .split_once("float3 ApplyDiffuseColorBoost(")
        .ok_or("Missing diffuse color operator")?
        .1;
    out.extend_from_slice(b"float3 ApplyDiffuseColorBoost(");
    out.extend_from_slice(
        diffuse
            .replace("View.DiffuseOverrideParameter", "float4(0,0,0,1)")
            .as_bytes(),
    );
    Ok(())
}
