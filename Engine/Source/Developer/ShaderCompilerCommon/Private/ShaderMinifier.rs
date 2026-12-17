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
        if words.get(cursor) == Some(&"[") {
            let Some(close) = words[cursor..].iter().position(|&w| w == "]") else {
                return false;
            };
            cursor += close + 1;
        }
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
                        | "MaterialFloat"
                        | "FLumenMaterialData"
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
        "half ComputeReflectionCaptureMipFromRoughness(",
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
            "float3 EvaluateSkyRadiance(float3 Direction, float PrefilterCubemapResolution, float3 SkyColor, float SkylightPrefilterMipBias)",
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

/// Guard both mounted history blocks without placing group barriers inside a branch.
fn link_radiosity_history(source: &str) -> Result<String, String> {
    const GUARD: &str = "#if TEMPORAL_ACCUMULATION";
    let mut result = String::with_capacity(source.len());
    let mut remaining = source;
    for section in ["tile age", "radiance"] {
        let (before, body) = remaining
            .split_once(GUARD)
            .ok_or_else(|| format!("Missing temporal {section} guard"))?;
        let (guarded, after) = body
            .split_once("#endif")
            .ok_or_else(|| format!("Incomplete temporal {section} block"))?;
        if guarded.contains("#if") || guarded.contains("GroupMemoryBarrier") {
            return Err(format!("Unsupported temporal {section} control flow"));
        }
        result.push_str(before);
        result.push_str("#if TEMPORAL_ACCUMULATION\nif(RadiosityTemporalEnabled){\n");
        result.push_str(guarded);
        result.push_str("\n}\n#endif");
        remaining = after;
    }
    result.push_str(remaining);
    Ok(result)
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
            "float CalculateProbeVisibility(",
        ),
    ] {
        group(&mut output, common, start, end)
            .map_err(|e| format!("Resolve radiosity common block {start}: {e}"))?;
    }
    let signature = "float CalculateProbeVisibility(";
    let (_, tail) = common
        .split_once(signature)
        .ok_or("Missing probe visibility signature")?;
    let (args, body) = tail
        .split_once('{')
        .ok_or("Missing probe visibility arguments")?;
    let (body, _) = body
        .split_once("\n}")
        .ok_or("Incomplete probe visibility function")?;
    output.extend_from_slice(signature.as_bytes());
    output.extend_from_slice(args.as_bytes());
    output.extend_from_slice(b"{\n    if(ProbeOcclusionStrength<=0)return 1.0f;\n");
    output.extend_from_slice(body.as_bytes());
    output.extend_from_slice(b"\n}\n");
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
    output.extend_from_slice(b"\n#undef FILTERING_KERNEL_SIZE\n#define FILTERING_KERNEL_SIZE 2\n");
    output.extend_from_slice(
        spatial
            .replace(
                "LumenRadiositySpatialFilterProbeRadiance",
                "LumenRadiositySpatialFilterWide",
            )
            .as_bytes(),
    );
    output.extend_from_slice(b"\n#undef FILTERING_KERNEL_SIZE\n#define FILTERING_KERNEL_SIZE 1\n");
    let convert = compute_kernel(kernels, "LumenRadiosityConvertToSH")
        .map_err(|e| format!("Load SH projection: {e}"))?;
    if !convert.contains("TraceRadianceAtlas[") {
        return Err("Missing radiance source for SH projection".into());
    }
    // Keep the native projection loop in each variant so the unfiltered route needs no copy.
    output.extend_from_slice(
        convert
            .replace("LumenRadiosityConvertToSH", "LumenRadiosityConvertRawToSH")
            .as_bytes(),
    );
    output.push(b'\n');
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
    let integrate =
        link_radiosity_history(&integrate).map_err(|e| format!("Bind radiosity history: {e}"))?;
    output.extend_from_slice(
        integrate
            .replace(tile, "LoadIndirectTile(CardTileIndex)")
            .as_bytes(),
    );
    output.push(b'\n');
    Ok(output)
}

/// Assemble the opaque sampling and compositing functions for the reflection pipeline.
pub fn lumen_reflection_sampling(
    reflection: &[u8],
    rays: &[u8],
    combine: &[u8],
    composite: &[u8],
) -> Result<Vec<u8>, String> {
    let common = FShaderDefinitions::parse(reflection)
        .map_err(|e| format!("Index reflection coordinates: {e}"))?;
    let sampling = FShaderDefinitions::parse(rays)
        .map_err(|e| format!("Index random reflection directions: {e}"))?;
    let materials =
        FShaderDefinitions::parse(combine).map_err(|e| format!("Index reflection weights: {e}"))?;
    let composite = FShaderDefinitions::parse(composite)
        .map_err(|e| format!("Index reflection combination: {e}"))?;
    let mut output = Vec::new();
    output.extend_from_slice(b"\n#define MaxHalfFloat 65504.0f\n");
    common
        .append(
            &mut output,
            &[
                ("GetScreenTileJitter", &["uint2"]),
                ("GetMaxHitDistance", &[]),
                ("PackRayTraceDistance", &["float", "bool"]),
                ("UnpackRayTraceDistance", &["uint", "float", "bool"]),
                ("EncodeRayDistance", &["float", "bool"]),
                ("DecodeRayDistance", &["float", "bool"]),
            ],
        )
        .map_err(|e| format!("Link sample lattice and distance codec: {e}"))?;
    output.extend_from_slice(b"\n#undef MaxHalfFloat\n");
    materials
        .append(
            &mut output,
            &[
                ("ApplyLumenReflectionsSmoothBias", &["float"]),
                ("LumenCombineReflectionsAlpha", &["float", "bool"]),
                (
                    "RoughReflectionsDiffuseLerp",
                    &["float", "bool", "float", "float", "float"],
                ),
            ],
        )
        .map_err(|e| format!("Link material weighting: {e}"))?;
    let random = sampling
        .conditional("GenerateRandom", &["uint2"])
        .map_err(|e| format!("Select blue noise direction: {e}"))?;
    output.push(b'\n');
    output.extend_from_slice(random);
    output.push(b'\n');
    composite
        .append(
            &mut output,
            &[
                ("AddContrastAndSpecularScale", &["float3"]),
                (
                    "MixSpecularAndRoughReflections",
                    &["float", "bool", "float4", "float3"],
                ),
            ],
        )
        .map_err(|e| format!("Link reflection contrast and specular response: {e}"))?;
    Ok(output)
}

/// Keep mounted shader source out of the engine tree while linking the active permutations.
pub struct FReflectionDenoiserSources<'a> {
    pub common: &'a [u8],
    pub stochastic: &'a [u8],
    pub denoiser: &'a [u8],

    pub reflection: &'a [u8],
    pub temporal: &'a [u8],
    pub spatial: &'a [u8],
}

/// Select one shader entry and drop its dispatch semantics before calling it from a dense grid.
fn reflection_kernel(bytes: &[u8], name: &str) -> Result<String, String> {
    let source = std::str::from_utf8(bytes).map_err(|e| format!("Decode {name}: {e}"))?;
    let signature = format!("void {name}(");
    let (_, suffix) = source
        .split_once(&signature)
        .ok_or_else(|| format!("Missing reflection shader {name}"))?;
    let (_, body) = suffix
        .split_once('{')
        .ok_or_else(|| format!("Missing body of {name}"))?;
    let start = source.len() - body.len();
    let mut level = 1usize;
    for token in tokens(body).map_err(|e| format!("Scan {name}: {e}"))? {
        match &body[token.clone()] {
            "{" => level += 1,
            "}" => {
                level -= 1;
                if level == 0 {
                    let end = start + token.end;
                    let header = format!("void Mounted{name}(uint2 GroupId,uint2 GroupThreadId){{");
                    return Ok(header + &source[start..end]);
                }
            }
            _ => {}
        }
    }
    Err(format!("Unbalanced reflection shader {name}"))
}

/// Redirect a texture destination while retaining the native right hand side.
fn reflection_store(kernel: &mut String, target: &str, writer: &str) -> Result<(), String> {
    let spans = tokens(kernel).map_err(|e| format!("Index storage for {target}: {e}"))?;
    let mut matches = spans
        .iter()
        .enumerate()
        .filter(|(_, span)| &kernel[(*span).clone()] == target);
    let Some((index, span)) = matches.next() else {
        return Err(format!("Missing reflection output {target}"));
    };
    if matches.next().is_some() {
        return Err(format!("Ambiguous reflection output {target}"));
    }
    let tail = &spans[index + 1..];
    let assign = tail
        .iter()
        .position(|s| &kernel[s.clone()] == "=")
        .ok_or_else(|| format!("Missing assignment to {target}"))?;
    let end = tail
        .iter()
        .position(|s| &kernel[s.clone()] == ";")
        .ok_or_else(|| format!("Unterminated write to {target}"))?;
    if assign >= end
        || assign < 3
        || &kernel[tail[0].clone()] != "["
        || &kernel[tail[assign - 1].clone()] != "]"
    {
        return Err(format!("Expected indexed storage for {target}"));
    }
    let coord = &kernel[tail[0].end..tail[assign - 1].start];
    let expression = &kernel[tail[assign].end..tail[end].start];
    let call = format!("{writer}({coord},{expression})");
    kernel.replace_range(span.start..tail[end].start, &call);
    Ok(())
}

/// Bind the shared opaque denoiser view without changing its closure or pixel arithmetic.
fn reflection_view(source: &mut String) -> Result<(), String> {
    for (operand, replacement) in [
        (
            "GetReflectionResolveScreenCoord",
            "DenseReflectionScreenCoord",
        ),
        (
            "GetLumenMaterialCoord_Reflection",
            "ReflectionMaterialCoord",
        ),
        ("TileData, ClosureIndex", "TileData, 0u"),
    ] {
        bind_shader_operand(source, operand, replacement)
            .map_err(|e| format!("Bind reflection dispatch: {e}"))?;
    }
    for (field, value) in [
        ("View.ViewRectMinAndSize", "int4(0,0,PrimaryExtent)"),
        ("View.BufferSizeAndInvSize", "ReflectionBufferSize()"),
        (
            "View.ScreenPositionScaleBias",
            "ReflectionScreenScaleBias()",
        ),
        (
            "GetTranslatedWorldPositionFromScreenUV(",
            "ReflectionPositionFromUV(",
        ),
        ("ReadMaterialData(", "ReadReflectionMaterial("),
        ("GetLumenMaterialCoord(", "ReflectionMaterialCoord("),
    ] {
        *source = source.replace(field, value);
    }
    Ok(())
}

/// Connect a four-tap history gather to the prior frame's packed radiance and moments.
fn reflection_history(defs: &FShaderDefinitions<'_>) -> Result<String, String> {
    let history = defs
        .conditional(
            "GetLightingHistory",
            &[
                "float2", "uint", "float", "float", "float4", "bool", "float3", "float3", "float",
                "float", "FDebug",
            ],
        )
        .map_err(|e| format!("Select reprojection kernel: {e}"))?;
    let mut body = std::str::from_utf8(history)
        .map_err(|e| format!("Decode reprojection kernel: {e}"))?
        .to_owned();
    for (texture, channel, suffix, read) in [
        (
            "SceneDepthHistory",
            "Red",
            ".xy",
            "ReflectionDepthQuad(HistoryScreenCoord)",
        ),
        (
            "SpecularHistoryTexture",
            "Red",
            "",
            "ReflectionColorQuad(HistoryScreenCoord,0)",
        ),
        (
            "SpecularHistoryTexture",
            "Green",
            "",
            "ReflectionColorQuad(HistoryScreenCoord,1)",
        ),
        (
            "SpecularHistoryTexture",
            "Blue",
            "",
            "ReflectionColorQuad(HistoryScreenCoord,2)",
        ),
        (
            "SpecularHistoryTexture",
            "Alpha",
            "",
            "ReflectionColorQuad(HistoryScreenCoord,3)",
        ),
        (
            "NumFramesAccumulatedHistoryTexture",
            "Red",
            "",
            "ReflectionAgeQuad(HistoryScreenCoord)",
        ),
    ] {
        let expr = format!(
            "{texture}.Gather{channel}(GlobalPointClampedSampler, HistoryGatherUV{suffix}).wzxy"
        );
        bind_shader_operand(&mut body, &expr, read)
            .map_err(|e| format!("Gather {texture}.{channel}: {e}"))?;
    }
    Ok(body
        .replace("GetHistoryScreenPosition(", "ReflectionHistoryPosition(")
        .replace("ConvertFromDeviceZ(", "ScreenLinearDepth(")
        .replace(
            "FLightingHistory History;",
            "FLightingHistory History=(FLightingHistory)0;",
        )
        .replace(
            "PrevSceneColorPreExposureCorrection",
            "ReflectionHistoryCorrection(HistoryScreenCoord)",
        ))
}

/// Link the original neighborhood clamp, virtual hit and receiver accumulation paths.
fn reflection_temporal(bytes: &[u8], output: &mut Vec<u8>) -> Result<(), String> {
    let defs = FShaderDefinitions::parse(bytes)
        .map_err(|e| format!("Index reflection temporal filter: {e}"))?;
    for name in ["FDebug", "FNeighborhood", "FLightingHistory"] {
        output.extend_from_slice(
            defs.structure(name)
                .map_err(|e| format!("Bind denoiser type {name}: {e}"))?,
        );
        output.push(b'\n');
    }
    defs.append(
        output,
        &[
            ("PackLighting", &["float4"]),
            ("UnpackLighting", &["uint2"]),
            ("GetNeighborhood", &["uint2", "float3", "float", "FDebug"]),
        ],
    )
    .map_err(|e| format!("Link temporal neighborhood: {e}"))?;
    let history =
        reflection_history(&defs).map_err(|e| format!("Bind prior reflection frame: {e}"))?;
    output.push(b'\n');
    output.extend_from_slice(history.as_bytes());
    output.push(b'\n');
    let mut kernel = reflection_kernel(bytes, "LumenReflectionDenoiserTemporalCS")
        .map_err(|e| format!("Load temporal pass: {e}"))?;
    reflection_view(&mut kernel).map_err(|e| format!("Bind temporal view: {e}"))?;
    for (src, dst) in [
        (
            "ResolvedSpecularLighting[ResolvedSpecularCoord].xyz",
            "ReflectionResolvedColor(ResolvedSpecularCoord.xy)",
        ),
        (
            "ResolvedReflectionsDepth[Coord.SvPositionFlatten].x",
            "ReflectionResolvedDistance(Coord.SvPosition)",
        ),
        // The static opaque permutation uses camera motion and an unbound velocity surface.
        ("VelocityTexture[Coord.SvPosition]", "float4(0,0,0,0)"),
        (
            "if (bSpecularLightingValid)",
            "if (bSpecularLightingValid && HasPreviousProjection() && (ReflectionTraceFlags&1024u)!=0)",
        ),
        ("GetScreenTileJitter(", "ReflectionTileJitter("),
    ] {
        bind_shader_operand(&mut kernel, src, dst)
            .map_err(|e| format!("Bind temporal input: {e}"))?;
    }
    reflection_store(
        &mut kernel,
        "RWSpecularAndSecondMoment",
        "WriteReflectionMoments",
    )
    .map_err(|e| format!("Bind temporal lighting: {e}"))?;
    reflection_store(&mut kernel, "RWNumFramesAccumulated", "WriteReflectionAge")
        .map_err(|e| format!("Bind temporal age: {e}"))?;
    output.extend_from_slice(kernel.as_bytes());
    output.push(b'\n');
    Ok(())
}

/// Link the native variance filter over the same opaque reflection surfaces.
fn reflection_spatial(bytes: &[u8], output: &mut Vec<u8>) -> Result<(), String> {
    let defs = FShaderDefinitions::parse(bytes)
        .map_err(|e| format!("Index reflection spatial filter: {e}"))?;
    defs.append(
        output,
        &[
            ("TonemapLighting", &["float3", "float"]),
            ("InverseTonemapLighting", &["float3", "float"]),
        ],
    )
    .map_err(|e| format!("Link disocclusion tonemap: {e}"))?;
    output.extend_from_slice(
        defs.conditional("IsLightingValidForDenoiser", &["float3"])
            .map_err(|e| format!("Load opaque validity predicate: {e}"))?,
    );
    output.push(b'\n');
    let mut kernel = reflection_kernel(bytes, "LumenReflectionDenoiserSpatialCS")
        .map_err(|e| format!("Load spatial pass: {e}"))?;
    reflection_view(&mut kernel).map_err(|e| format!("Bind spatial view: {e}"))?;
    for (src, dst) in [
        (
            "SpecularLightingAndSecondMomentTexture[Coord.SvPositionFlatten]",
            "ReadReflectionMoments(Coord.SvPosition)",
        ),
        (
            "NumFramesAccumulatedTexture[Coord.SvPositionFlatten]",
            "ReadReflectionAge(Coord.SvPosition)",
        ),
        (
            "SpecularLightingAndSecondMomentTexture[uint3(NeighborCoord, Coord.SvPositionFlatten.z)]",
            "ReadReflectionMoments(NeighborCoord)",
        ),
    ] {
        bind_shader_operand(&mut kernel, src, dst)
            .map_err(|e| format!("Bind spatial input: {e}"))?;
    }
    reflection_store(
        &mut kernel,
        "RWSpecularIndirectAccumulated",
        "WriteFilteredReflection",
    )
    .map_err(|e| format!("Bind spatial output: {e}"))?;
    output.extend_from_slice(kernel.as_bytes());
    output.push(b'\n');
    Ok(())
}

/// Resolve both reflection denoiser passes against their mounted common definitions.
pub fn lumen_reflection_denoiser(
    sources: FReflectionDenoiserSources<'_>,
) -> Result<Vec<u8>, String> {
    let common = FShaderDefinitions::parse(sources.common)
        .map_err(|e| format!("Index reflection math: {e}"))?;
    let stochastic = FShaderDefinitions::parse(sources.stochastic)
        .map_err(|e| format!("Index stochastic lighting: {e}"))?;
    let shared = FShaderDefinitions::parse(sources.denoiser)
        .map_err(|e| format!("Index reflection transforms: {e}"))?;
    let mut output = Vec::new();
    let factors = common
        .conditional("LuminanceFactors", &[])
        .map_err(|e| format!("Select working space luminance: {e}"))?;
    let factors =
        std::str::from_utf8(factors).map_err(|e| format!("Decode working space luminance: {e}"))?;
    output.extend_from_slice(
        factors
            .replace("LuminanceFactors", "ReflectionLuminanceFactors")
            .replace(
                "#if WORKING_COLOR_SPACE_IS_SRGB || MATERIAL_DOMAIN_UI",
                "#if 1",
            )
            .as_bytes(),
    );
    output.push(b'\n');
    let atan = common
        .definition("AtanFast", Some(&["MaterialFloat"]))
        .map_err(|e| format!("Load lobe angle approximation: {e}"))?;
    let atan = std::str::from_utf8(atan).map_err(|e| format!("Decode lobe approximation: {e}"))?;
    output.extend_from_slice(atan.replace("MaterialFloat", "float").as_bytes());
    output.push(b'\n');
    stochastic
        .append(
            &mut output,
            &[
                ("IsLightingValid", &["half3"]),
                ("GetSpecularLobeHalfAngle", &["float"]),
                ("DegreesToRadians", &["float"]),
            ],
        )
        .map_err(|e| format!("Bind stochastic specular functions: {e}"))?;
    shared
        .append(
            &mut output,
            &[
                ("RGBToDenoiserSpace", &["float3"]),
                ("RGBAToDenoiserSpace", &["float4"]),
                ("DenoiserSpaceToRGB", &["float3"]),
                ("GetMaxFramesAccumulated", &["uint", "float"]),
                ("PackNumFramesAccumulated", &["half"]),
                ("UnpackNumFramesAccumulated", &["half"]),
            ],
        )
        .map_err(|e| format!("Bind history transforms: {e}"))?;

    let reflection = FShaderDefinitions::parse(sources.reflection)
        .map_err(|e| format!("Index reflection materials: {e}"))?;
    reflection
        .append(
            &mut output,
            &[
                ("ApplySmoothBias", &["float"]),
                ("ApplySmoothBias", &["FLumenMaterialData", "bool"]),
            ],
        )
        .map_err(|e| format!("Bind material bias: {e}"))?;
    reflection_temporal(sources.temporal, &mut output)
        .map_err(|e| format!("Link temporal reflections: {e}"))?;
    reflection_spatial(sources.spatial, &mut output)
        .map_err(|e| format!("Link spatial reflections: {e}"))?;
    Ok(output)
}

/// Link the mounted Lumen hit test to view-relative depth and packed scene history.
pub fn lumen_screen_tracing(
    screen: &[u8],
    ssrt: &[u8],
    common: &[u8],
    hardware: &[u8],
) -> Result<Vec<u8>, String> {
    let tracing = FShaderDefinitions::parse(screen)
        .map_err(|e| format!("Index Lumen screen tracing: {e}"))?;
    let shared = FShaderDefinitions::parse(ssrt)
        .map_err(|e| format!("Index screen-space ray helpers: {e}"))?;
    let vignette = shared
        .definition("ComputeHitVignetteFromScreenPos", Some(&["float2"]))
        .map_err(|e| format!("Link hit vignette: {e}"))?;
    let sample = shared
        .definition(
            "SampleScreenColor",
            Some(&["Texture2D", "SamplerState", "float2"]),
        )
        .map_err(|e| format!("Link scene history point sample: {e}"))?;
    let bias = tracing
        .definition(
            "ApplyScreenSpaceRayBias",
            Some(&["float3", "float3", "float2", "float"]),
        )
        .map_err(|e| format!("Link screen ray origin bias: {e}"))?;
    let hit = tracing
        .definition(
            "SampleSceneColorAtHit",
            Some(&["float3", "float3", "uint2", "float", "float3"]),
        )
        .map_err(|e| format!("Link Lumen hit test: {e}"))?;
    let mut source = String::new();
    let mut origin = std::str::from_utf8(bias)
        .map_err(|e| format!("Decode screen bias function: {e}"))?
        .to_owned();
    for (from, to) in [
        (
            "View.ScreenPositionScaleBias.xy",
            "LumenSceneScreenScaleBias().xy",
        ),
        (
            "View.ScreenPositionScaleBias.wz",
            "LumenSceneScreenScaleBias().wz",
        ),
    ] {
        bind_shader_operand(&mut origin, from, to)
            .map_err(|e| format!("Bind ray bias projection: {e}"))?;
    }
    for chunk in [vignette, sample, origin.as_bytes(), hit] {
        source.push_str(
            std::str::from_utf8(chunk).map_err(|e| format!("Decode screen-space function: {e}"))?,
        );
        source.push('\n');
    }
    for (from, to) in [
        ("View.BufferSizeAndInvSize.zw", "LumenSceneBufferSize().zw"),
        (
            "GetScreenPositionForProjectionType(",
            "LumenProjectedPosition(",
        ),
        (
            "View.ScreenToTranslatedWorld",
            "LumenScreenToTranslatedWorld()",
        ),
        ("SafeSaturate(", "saturate("),
        ("Texture2D Texture, SamplerState Sampler, ", ""),
        (
            "Texture.SampleLevel( Sampler, UV, 0 )",
            "ScreenHistoryColor(UV)",
        ),
        (
            "View.TranslatedWorldToClip",
            "ScreenTranslatedWorldToClip()",
        ),
        (
            "View.ScreenPositionScaleBias.xy",
            "LumenSceneScreenScaleBias().xy",
        ),
        (
            "View.ScreenPositionScaleBias.wz",
            "LumenSceneScreenScaleBias().wz",
        ),
        (
            "SceneDepthTexture.SampleLevel(GlobalPointClampedSampler,",
            "LumenScenePointDepth(",
        ),
        ("ConvertFromDeviceZ(", "ScreenLinearDepth("),
        ("GetCameraVectorFromTranslatedWorldPosition(", "normalize("),
        (
            "SampleSceneColorNormalTreshold",
            "ReflectionHistoryNormalThreshold()",
        ),
        ("GetHistoryScreenPosition(", "ScreenHistoryPosition("),
        ("View.StateFrameIndexMod8", "(LumenViewFrameIndex()&7u)"),
        (
            "PrevScreenPositionScaleBiasForDepth.xy",
            "LumenSceneScreenScaleBias().xy",
        ),
        (
            "PrevScreenPositionScaleBiasForDepth.zw",
            "LumenSceneScreenScaleBias().wz",
        ),
        (
            "Texture2DSampleLevel(HistorySceneDepth, GlobalPointClampedSampler,",
            "ScreenHistoryDepth(",
        ),
        (
            "PrevScreenPositionScaleBias.xy",
            "LumenSceneScreenScaleBias().xy",
        ),
        (
            "PrevScreenPositionScaleBias.zw",
            "LumenSceneScreenScaleBias().wz",
        ),
        (
            "PrevSceneColorBilinearUVMin",
            "(0.5*LumenSceneBufferSize().zw)",
        ),
        (
            "PrevSceneColorBilinearUVMax",
            "((float2(PrimaryExtent)-0.5)*LumenSceneBufferSize().zw)",
        ),
        ("PrevSceneColorTexture, GlobalPointClampedSampler, ", ""),
        // Screen history stores linear radiance before pre-exposure.
        (
            "PrevSceneColorPreExposureCorrection * View.OneOverPreExposure",
            "1.0f",
        ),
    ] {
        bind_shader_operand(&mut source, from, to)
            .map_err(|e| format!("Bind Lumen scene history: {e}"))?;
    }
    let mut output = source.into_bytes();
    let distant = tracing
        .definition("DistantScreenTrace", None)
        .map_err(|e| format!("Find far screen trace: {e}"))?;
    output.extend_from_slice(
        &distant_screen_kernel(common, ssrt, distant, hardware)
            .map_err(|e| format!("Link distant reflections: {e}"))?,
    );
    Ok(output)
}

/// Assemble the perspective SSRT path and the miss continuation from mounted shader sources.
fn distant_screen_kernel(
    common: &[u8],
    ssrt: &[u8],
    trace: &[u8],
    hardware: &[u8],
) -> Result<Vec<u8>, String> {
    let ssrt = std::str::from_utf8(ssrt).map_err(|e| format!("Decode SSRT source: {e}"))?;
    let hardware =
        std::str::from_utf8(hardware).map_err(|e| format!("Decode reflection rays: {e}"))?;
    let definitions =
        FShaderDefinitions::parse(common).map_err(|e| format!("Index projection helpers: {e}"))?;
    let sphere = definitions
        .definition("RayIntersectSphere", Some(&["float3", "float3", "float4"]))
        .map_err(|e| format!("Link sphere intersection: {e}"))?;
    let mut out = b"\n#if UE_INLINE_RAY_TRACING\n".to_vec();
    out.extend_from_slice(sphere);
    out.push(b'\n');
    for (start, end) in [
        ("#define SSRT_SAMPLE_BATCH_SIZE", "#include"),
        (
            "float GetStepScreenFactorToClipAtScreenEdge(",
            "float4 ApplyProjMatrix(",
        ),
        ("struct FSSRTTileInfos", "bool RayCast("),
    ] {
        group(&mut out, ssrt, start, end).map_err(|e| format!("Link screen ray block: {e}"))?;
    }
    out.extend_from_slice(trace);
    out.extend_from_slice(br#"
// Continue a missed world ray in translated coordinates beyond the culling sphere.
bool ReflectionDistantScreenTrace(float3 translatedOrigin,float3 direction,uint2 traceCoord,inout float3 lighting)
{
    bool distantHit=false;
    bool bNeedsFog=true;
    float2 factor=ViewExtent/(2.0*HierarchyBase());
    float4 HZBUvFactorAndInvFactor=float4(factor,rcp(factor));
"#);
    let start = hardware
        .find("#if DISTANT_SCREEN_TRACES")
        .ok_or("Missing hardware distant reflection branch")?;
    group(
        &mut out,
        &hardware[start..],
        "#if DISTANT_SCREEN_TRACES",
        "#if DIM_RADIANCE_CACHE",
    )
    .map_err(|e| format!("Link distant ray interval: {e}"))?;
    out.extend_from_slice(b"\nreturn distantHit;\n}\n#endif\n");
    let mut code = String::from_utf8(out).map_err(|e| format!("Read SSRT kernel: {e}"))?;
    bind_distant_screen_ray(&mut code).map_err(|e| format!("Bind distant ray view: {e}"))?;
    Ok(code.into_bytes())
}

/// Map the mounted ray caster to the reverse-Z pyramid and the linear scene history.
fn bind_distant_screen_ray(code: &mut String) -> Result<(), String> {
    for (token, value) in [
        ("#if DISTANT_SCREEN_TRACES", "#if 1"),
        ("RayIntersectSphere(", "ReflectionIntersectSphere("),
        ("View.TranslatedWorldCameraOrigin", "float3(0,0,0)"),
        (
            "View.TranslatedWorldToView",
            "ScreenTranslatedWorldToView()",
        ),
        (
            "View.TranslatedWorldToClip",
            "ScreenTranslatedWorldToClip()",
        ),
        (
            "mul(float4(0, 0, RayEndWorldDistance, 0), View.ViewToClip)",
            "float4(0,0,0,RayEndWorldDistance)",
        ),
        ("IsOrthoProjection()", "false"),
        (
            "View.ViewSizeAndInvSize",
            "float4(PrimaryExtent,rcp(float2(PrimaryExtent)))",
        ),
        ("ScreenPosToViewportUV(", "ReflectionViewportUV("),
        (
            "View.ScreenPositionScaleBias",
            "LumenSceneScreenScaleBias()",
        ),
        (
            "PrevScreenPositionScaleBias.xy",
            "LumenSceneScreenScaleBias().xy",
        ),
        (
            "PrevScreenPositionScaleBias.zw",
            "LumenSceneScreenScaleBias().wz",
        ),
        ("Texture2D Texture, SamplerState Sampler,", ""),
        (
            "Texture.SampleLevel(Sampler, SamplesUV[j], SamplesMip[j]).r",
            "ScreenFurthestHZB(SamplesUV[j], SamplesMip[j])",
        ),
        ("FarDepthValue", "0.0f"),
        (
            "DistantScreenTraceFurthestHZBTexture, GlobalPointClampedSampler,",
            "",
        ),
        ("DistantScreenTraceSlopeCompareTolerance", "PreviousUp.w"),
        ("DistantScreenTraceStepOffsetBias", "ExposureLuminance.y"),
        ("DistantScreenTraceMaxTraceDistance", "PreviousRight.w"),
        ("DistantScreenTracesStartDistance", "PreviousEye.w"),
        ("View.StateFrameIndexMod8", "(LumenViewFrameIndex()&7u)"),
        ("GetHistoryScreenPosition(", "ScreenHistoryPosition("),
        (
            "PrevSceneColorBilinearUVMin",
            "(0.5*LumenSceneBufferSize().zw)",
        ),
        (
            "PrevSceneColorBilinearUVMax",
            "((float2(PrimaryExtent)-0.5)*LumenSceneBufferSize().zw)",
        ),
        ("PrevSceneColorTexture, GlobalPointClampedSampler, ", ""),
        (
            "PrevSceneColorPreExposureCorrection * View.OneOverPreExposure",
            "1.0f",
        ),
        ("Result.bIsHit", "distantHit"),
        ("Ray.Origin", "translatedOrigin"),
        ("RayData.Direction", "direction"),
        ("ReflectionTracingCoord.Coord", "traceCoord"),
        ("TraceResult.Lighting", "lighting"),
        ("ConvertFromDeviceZ(", "ScreenLinearDepth("),
        (
            "UNROLL_N(SSRT_SAMPLE_BATCH_SIZE)",
            "[unroll(SSRT_SAMPLE_BATCH_SIZE)]",
        ),
        ("LOOP", "[loop]"),
        ("BRANCH", "[branch]"),
        ("FLATTEN", "[flatten]"),
        (" PI", " 3.14159265358979323846f"),
    ] {
        if !code.contains(token) {
            return Err(format!("Missing screen trace expression {token}"));
        }
        *code = code.replace(token, value);
    }
    Ok(())
}

/// Retain the native compute loop while routing the grid through structured D3D12 views.
fn fog_integration_kernel(volume: &str) -> Result<String, String> {
    let mut source = compute_kernel(volume, "FinalIntegrationCS")
        .map_err(|e| format!("Read volume integration loop: {e}"))?;
    for (operand, binding) in [
        (
            "void FinalIntegrationCS(uint3 GroupId,uint3 DispatchThreadId,uint3 GroupThreadId)",
            "void IntegrateHeightFogColumn(uint3 DispatchThreadId)",
        ),
        ("VolumetricFog.ViewGridSizeInt.z", "int(FogGrid().size.z)"),
        (
            "LightScattering[LayerCoordinate]",
            "LoadFog(FogAddress(LayerCoordinate,FogGrid().size))",
        ),
        ("VolumetricFogNearFadeInDistanceInv", "FogGrid().nearFade"),
        (
            "RWIntegratedLightScattering[LayerCoordinate] = float4(AccumulatedLighting, AccumulatedTransmittance);",
            "SceneOutput[FogAddress(LayerCoordinate,FogGrid().size)] = PackFog(float4(AccumulatedLighting,AccumulatedTransmittance));",
        ),
    ] {
        bind_shader_operand(&mut source, operand, binding)
            .map_err(|e| format!("Bind volume integration operand {operand}: {e}"))?;
    }
    Ok(source)
}

/// Specialize the native cubic filter at shader compile time for each quality level.
fn fog_filter_kernel(fog: &[u8]) -> Result<String, String> {
    let definitions =
        FShaderDefinitions::parse(fog).map_err(|e| format!("Index fog filter: {e}"))?;
    let function = definitions
        .conditional("SampleVolumetricFogFiltered", &["float3"])
        .map_err(|e| format!("Read volumetric filter permutations: {e}"))?;
    let mut source = std::str::from_utf8(function)
        .map_err(|e| format!("Decode volumetric filter: {e}"))?
        .to_owned();
    for (operand, binding) in [
        ("View.VolumetricFogGridSize", "float3(FogGrid().size)"),
        ("View.VolumetricFogUVMax", "FogGrid().uvMax"),
    ] {
        bind_shader_operand(&mut source, operand, binding)
            .map_err(|e| format!("Bind volume filter operand {operand}: {e}"))?;
    }
    let inverse = "View.VolumetricFogInvGridSize";
    if source.matches(inverse).count() != 2 {
        return Err("Expected two cubic volume sample positions".into());
    }
    source = source.replace(inverse, "rcp(float3(FogGrid().size))");
    let mut permutations = String::new();
    for quality in 0..=2 {
        permutations.push_str(&format!(
            "#define PERMUTATION_VOLUMETRIC_FOG_FILTERING_QUALITY {quality}\n"
        ));
        permutations.push_str(&source.replace(
            "SampleVolumetricFogFiltered",
            &format!("FogFilterQuality{quality}"),
        ));
        permutations.push_str("\n#undef PERMUTATION_VOLUMETRIC_FOG_FILTERING_QUALITY\n");
    }
    Ok(permutations)
}

/// Reconstruct the froxel center with the mounted grid transform and reversed device depth.
fn fog_cell_position(froxel: &[u8]) -> Result<String, String> {
    let definitions = FShaderDefinitions::parse(froxel)
        .map_err(|e| format!("Index froxel coordinate transform: {e}"))?;
    let body = definitions
        .definition(
            "ComputeFroxelGridCellTranslatedWorldPosition",
            Some(&["uint2", "float3", "float4x4", "uint3", "float3", "float"]),
        )
        .map_err(|e| format!("Find translated cell transform: {e}"))?;
    let mut source = std::str::from_utf8(body)
        .map_err(|e| format!("Decode froxel transform: {e}"))?
        .to_owned();
    for (operand, binding) in [
        (
            "ComputeDepthFromZSlice(GridZParams,max(GridCoordinate.z+CellOffset.z,0.0f))",
            "FogDepthFromSlice(GridZParams,max(GridCoordinate.z+CellOffset.z,0.0f))",
        ),
        ("ConvertToDeviceZ(SceneDepth)", "NearClip/SceneDepth"),
    ] {
        bind_shader_operand(&mut source, operand, binding)
            .map_err(|e| format!("Bind cell transform {operand}: {e}"))?;
    }
    Ok(source)
}

/// Assemble the mounted volumetric integration and interpolation library.
pub fn volumetric_fog(
    volume: &[u8],
    fog: &[u8],
    froxel: &[u8],
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let source = std::str::from_utf8(volume).map_err(|e| format!("Decode volume kernels: {e}"))?;
    let coordinate = fog_cell_position(froxel).map_err(|e| format!("Build froxel grid: {e}"))?;
    let mut kernels =
        fog_integration_kernel(source).map_err(|e| format!("Build integration pass: {e}"))?;
    kernels.push_str("\n#undef ENERGY_CONSERVING_INTEGRATION\n");
    kernels.push_str(&fog_filter_kernel(fog).map_err(|e| format!("Build fog filters: {e}"))?);
    Ok((coordinate.into_bytes(), kernels.into_bytes()))
}

/// Locate an overload whose trailing arguments use vector default expressions.
fn height_fog_integrator<'a>(definitions: &FShaderDefinitions<'a>) -> Result<&'a str, String> {
    let entries = definitions
        .words
        .windows(3)
        .enumerate()
        .filter(|(_, head)| head == &["half4", "GetExponentialHeightFog", "("]);
    let mut selected = None;
    for (index, _) in entries {
        let args = &definitions.words[index + 3..];
        let Some(end) = args.iter().position(|w| *w == "{") else {
            continue;
        };
        if !args[..end].contains(&"bOverrideOrigin") {
            continue;
        }
        let mut level = 0usize;
        let mut finish = None;
        for (i, word) in args.iter().enumerate().skip(end) {
            match *word {
                "{" => level += 1,
                "}" => {
                    level = level.checked_sub(1).ok_or("Unbalanced height fog block")?;
                    if level == 0 {
                        finish = Some(definitions.spans[index + 3 + i].end);
                        break;
                    }
                }
                _ => {}
            }
        }
        let start = definitions.spans[index].start;
        let stop = finish.ok_or("Incomplete height fog integrator")?;
        let body = std::str::from_utf8(&definitions.bytes[start..stop])
            .map_err(|e| format!("Decode native height integrator: {e}"))?;
        if selected.replace(body).is_some() {
            return Err("Ambiguous height fog override".into());
        }
    }
    selected.ok_or_else(|| "Missing ray origin override in height fog".into())
}

/// Specialize the mounted integration code to a view with analytic inscattering.
fn bind_height_fog_view(definitions: &FShaderDefinitions<'_>) -> Result<String, String> {
    let mut source = height_fog_integrator(definitions)
        .map_err(|e| format!("Read height fog kernel: {e}"))?
        .to_owned();
    for (expression, replacement) in [
        ("ViewState InView", "FHeightFogView InView"),
        (
            "DFHackToFloat(InView.WorldCameraOrigin)",
            "InView.WorldCameraOrigin",
        ),
        ("GetFogStructData(EyeIndex)", "ReadHeightFog(EyeIndex)"),
        (
            "ComputeInscatteringColor(CameraToReceiver, CameraToReceiverLength, FogData, EyeIndex)",
            "FogData.ExponentialFogColorParameter.xyz",
        ),
    ] {
        bind_shader_operand(&mut source, expression, replacement)
            .map_err(|e| format!("Bind height fog operand {expression}: {e}"))?;
    }
    Ok(source)
}

/// Bind the traced-ray origin and pre-exposure explicitly across both Lumen helpers.
fn bind_traced_height_fog(bytes: &[u8]) -> Result<String, String> {
    let functions =
        FShaderDefinitions::parse(bytes).map_err(|e| format!("Index Lumen fog: {e}"))?;
    let mut source = String::new();
    for (name, parameters) in [
        ("GetFogOnRay", &["float3", "float3", "float", "bool"][..]),
        (
            "GetFogOnLuminance",
            &["float3", "float3", "float3", "float", "bool"][..],
        ),
    ] {
        let body = functions
            .definition(name, Some(parameters))
            .map_err(|e| format!("Find {name}: {e}"))?;
        source.push_str(std::str::from_utf8(body).map_err(|e| format!("Decode {name}: {e}"))?);
        source.push('\n');
    }
    for (from, to) in [
        ("float4 GetFogOnRay(", "float4 GetFogOnRay(uint FogAddress,"),
        (
            "float3 GetFogOnLuminance(",
            "float3 GetFogOnLuminance(uint FogAddress, float PreExposure,",
        ),
        (
            "GetFogOnRay(RayOrigin, RayDir, HitPosDistance, bIsHit)",
            "GetFogOnRay(FogAddress,RayOrigin,RayDir,HitPosDistance,bIsHit)",
        ),
        (
            "ExcludeDistance, 0, GetPrimaryView()",
            "ExcludeDistance,FogAddress,ReadHeightFogView(FogAddress)",
        ),
        ("View.PreExposure", "PreExposure"),
    ] {
        bind_shader_operand(&mut source, from, to)
            .map_err(|e| format!("Bind traced fog {from}: {e}"))?;
    }
    Ok(source)
}

/// Link only the fog distributions, helper math and traced-ray entry points used by the scene.
pub fn height_fog_common(fog: &[u8], tracing: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let defs =
        FShaderDefinitions::parse(fog).map_err(|e| format!("Index height fog definitions: {e}"))?;
    let mut declarations = defs
        .structure("FogStructData")
        .map_err(|e| format!("Find fog uniform fields: {e}"))?
        .to_vec();
    let constant = defs
        .words
        .windows(5)
        .position(|w| w == ["static", "const", "float", "FLT_EPSILON2", "="])
        .ok_or("Missing height fog series threshold")?;
    let end = defs.words[constant..]
        .iter()
        .position(|word| *word == ";")
        .ok_or("Unterminated height fog series threshold")?;
    declarations.push(b'\n');
    declarations
        .extend_from_slice(&fog[defs.spans[constant].start..defs.spans[constant + end].end]);
    declarations.push(b'\n');
    for (function, parameters) in [
        (
            "CalculateLineIntegralShared",
            &["float", "float", "float"][..],
        ),
        (
            "PreComputeFogOriginFactor",
            &["float", "float", "float", "float"][..],
        ),
    ] {
        declarations.extend_from_slice(
            defs.definition(function, Some(parameters))
                .map_err(|e| format!("Link {function}: {e}"))?,
        );
        declarations.push(b'\n');
    }
    let mut kernel = bind_height_fog_view(&defs).map_err(|e| format!("Build fog view: {e}"))?;
    kernel.push('\n');
    kernel
        .push_str(&bind_traced_height_fog(tracing).map_err(|e| format!("Build traced fog: {e}"))?);
    Ok((declarations, kernel.into_bytes()))
}

/// Require a unique token sequence before rebinding a mounted shader operand.
fn bind_shader_operand(kernel: &mut String, expression: &str, access: &str) -> Result<(), String> {
    let spans = tokens(kernel).map_err(|e| format!("Index shader accesses: {e}"))?;
    let pattern = tokens(expression).map_err(|e| format!("Index shader operand: {e}"))?;
    if pattern.is_empty() {
        return Err("Empty shader operand".into());
    }
    let mut found = spans.windows(pattern.len()).filter(|window| {
        window
            .iter()
            .zip(&pattern)
            .all(|(a, b)| kernel[a.clone()] == expression[b.clone()])
    });
    let Some(first) = found.next() else {
        return Err(format!("Missing shader reference to {expression}"));
    };
    if found.next().is_some() {
        return Err(format!("Ambiguous shader reference to {expression}"));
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
        bind_shader_operand(&mut atomics, &texture, &packed)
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
        bind_shader_operand(&mut kernel, expression, access)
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
            bind_shader_operand(&mut kernel, &operand, &input)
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
        bind_shader_operand(&mut kernel, expression, access)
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
    // Both depth permutations use the same mounted traversal body.
    for (entry, full) in [("TraceHZB", 1), ("TraceHZBHalfResolution", 0)] {
        let defines = format!(
            "\n#define HZB_TRACE_INCLUDE_FULL_RES_DEPTH {full}\n#define HZB_TRACE_USE_BILINEAR_SAMPLED_DEPTH 0\n#define TERMINATE_ON_LOW_OCCUPANCY UE_INLINE_RAY_TRACING\n"
        );
        output.extend_from_slice(defines.as_bytes());
        let permutation = body.replacen("void TraceHZB(", &format!("void {entry}("), 1);
        output.extend_from_slice(permutation.as_bytes());
        output.extend_from_slice(b"\n#undef HZB_TRACE_INCLUDE_FULL_RES_DEPTH\n#undef HZB_TRACE_USE_BILINEAR_SAMPLED_DEPTH\n#undef TERMINATE_ON_LOW_OCCUPANCY\n");
    }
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
static uint SurfaceCacheFeedbackBufferTileWrapMask = 0;
static float SurfaceCacheFeedbackResLevelBias = 0;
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
// Validate the persistent scene ID before resolving a resident card group.
bool ReadCardRadiance(uint instance,float3 position,float3 normal,float radius,float depthBias,out float3 emission)
{
    emission=0;
    uint bytes;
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

    FSurfaceCacheSample sampleData=EvaluateRayHitFromSurfaceCache(SurfaceTraceCoord,mesh,position,normal,radius,depthBias,SurfaceHighResolution);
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

/// Assemble the read-only cache permutation separately from the writable gather lattice.
pub fn lumen_radiance_interpolation(source: &[u8], common: &[u8]) -> Result<Vec<u8>, String> {
    let geometry = FShaderDefinitions::parse(common)
        .map_err(|e| format!("Index cache projection helpers: {e}"))?;
    let sphere = geometry
        .definition("RayIntersectSphere", Some(&["float3", "float3", "float4"]))
        .map_err(|e| format!("Link radiance sphere intersection: {e}"))?;
    let definitions = FShaderDefinitions::parse(source)
        .map_err(|e| format!("Index radiance cache interpolation: {e}"))?;
    let mut output = sphere.to_vec();
    for ty in ["FRadianceCacheCoverage", "FRadianceCacheSample"] {
        output.push(b'\n');
        output.extend_from_slice(
            definitions
                .structure(ty)
                .map_err(|e| format!("Link cache payload {ty}: {e}"))?,
        );
    }
    definitions
        .append(
            &mut output,
            &[
                ("GetRadianceProbeCoordFloat", &["float3", "uint"]),
                (
                    "GetProbeTranslatedWorldPositionNoOffset",
                    &["uint3", "uint"],
                ),
                ("GetRadianceProbeClipmap", &["float3", "float"]),
                ("InitRadianceCacheCoverage", &[]),
                ("GetRadianceCacheCoverage", &["float3", "float3", "float"]),
            ],
        )
        .map_err(|e| format!("Link cache coverage and query interval: {e}"))?;
    append_cache_sampling(&definitions, &mut output)
        .map_err(|e| format!("Link directional probe queries: {e}"))?;
    let mut library = String::from_utf8(output)
        .map_err(|e| format!("Decode cache interpolation library: {e}"))?;
    bind_shader_operand(
        &mut library,
        "GetProbeTranslatedWorldPosition(ProbeCoord, ProbeClipmapIndex, ProbeIndex)",
        "GetProbeTranslatedWorldPositionNoOffset(ProbeCoord, ProbeClipmapIndex)",
    )
    .map_err(|e| format!("Bind radiance-only probe center: {e}"))?;
    bind_shader_operand(&mut library,
        "FProbeDepth ProbeDepth = DecodeProbeDepth(RadianceCacheDepthAtlas[ProbeAtlasCoord + ProbeTexelCoord].x)",
        "FProbeDepth ProbeDepth = DecodeProbeDepth(RadianceCacheDepthAtlas.Load(int3(uint2(ProbeAtlasCoord + ProbeTexelCoord),0)))")
        .map_err(|e| format!("Bind depth texture load: {e}"))?;
    Ok(library.into_bytes())
}

/// Select both atlas overloads before linking parallax, trilinear reconstruction and sky resolve.
fn append_cache_sampling(
    definitions: &FShaderDefinitions<'_>,
    output: &mut Vec<u8>,
) -> Result<(), String> {
    let entries: &[(&str, &[&str])] = &[
        ("SampleRadianceCacheProbe", &["float2", "float2", "float"]),
        ("SampleRadianceCacheProbe", &["uint", "float3", "float"]),
        (
            "SampleRadianceCacheProbeWithParallaxCorrection",
            &["uint3", "uint", "float3", "float3", "float"],
        ),
        (
            "LerpRadianceCacheSample",
            &["FRadianceCacheSample", "FRadianceCacheSample", "float"],
        ),
        (
            "RadianceCacheResolveSky",
            &["FRadianceCacheSample", "float3"],
        ),
        (
            "SampleRadianceCacheInterpolated",
            &[
                "FRadianceCacheCoverage",
                "float3",
                "float3",
                "float",
                "float",
            ],
        ),
    ];
    for (name, types) in entries {
        let body = definitions
            .conditional(name, types)
            .map_err(|e| format!("Link cache sample {name}({types:?}): {e}"))?;
        output.push(b'\n');
        output.extend_from_slice(body);
    }
    output.push(b'\n');
    Ok(())
}

/// Map the mounted gather's texture operands to the packed source and the actual typed history.
fn bind_radiance_probe_gather(kernel: &mut String) -> Result<(), String> {
    for (source, target) in [
        (
            "GetProbeTraceDataNoOffset(ProbeTraceData[ProbeTraceIndex])",
            "LoadCacheTrace(ProbeTraceIndex)",
        ),
        (
            "RadianceProbeAtlasTexture[ProbeTexelCoord + ProbeAtlasBaseCoord].xyz",
            "CacheSourceRadiance(ProbeTexelCoord + ProbeAtlasBaseCoord)",
        ),
        (
            "RadianceProbeAtlasTexture[NeighborTexelCoord + NeighborProbeAtlasBaseCoord].xyz",
            "CacheSourceRadiance(NeighborTexelCoord + NeighborProbeAtlasBaseCoord)",
        ),
        (
            "DepthProbeAtlasTexture[ProbeTexelCoord + ProbeAtlasBaseCoord]",
            "CacheSourceDepth(ProbeTexelCoord + ProbeAtlasBaseCoord)",
        ),
        (
            "DepthProbeAtlasTexture[NeighborTexelCoord + NeighborProbeAtlasBaseCoord]",
            "CacheSourceDepth(NeighborTexelCoord + NeighborProbeAtlasBaseCoord)",
        ),
        (
            "DepthProbeAtlasTexture[ProbeTexelCoordForNeighborOcclusionPosition + ProbeAtlasBaseCoord]",
            "CacheSourceDepth(ProbeTexelCoordForNeighborOcclusionPosition + ProbeAtlasBaseCoord)",
        ),
        (
            "DepthProbeAtlasTexture[NeighborProbeTexelCoordForOcclusionPosition + NeighborProbeAtlasBaseCoord]",
            "CacheSourceDepth(NeighborProbeTexelCoordForOcclusionPosition + NeighborProbeAtlasBaseCoord)",
        ),
        (
            "ProbeWorldOffset[TraceData.ProbeIndex].xyz",
            "CacheRadianceOffset()",
        ),
        (
            "GetProbeTranslatedWorldPosition(NeighborCoord, TraceData.ClipmapIndex, NeighborProbeIndirection.ProbeIndex)",
            "GetProbeTranslatedWorldPositionNoOffset(NeighborCoord, TraceData.ClipmapIndex)",
        ),
        (
            "BlueNoiseScalar(ProbeTexelCoord + ProbeAtlasBaseCoord, View.StateFrameIndexMod8)",
            "ScreenNoiseScalar(ProbeTexelCoord + ProbeAtlasBaseCoord, LumenViewFrameIndex() & 7u)",
        ),
        (
            "uint2 TempProbeCoord = uint2(ProbeTraceIndex & TempProbeAtlasResolutionModuloMask, ProbeTraceIndex >> TempProbeAtlasResolutionDivideShift);",
            "",
        ),
        (
            "RadianceProbeResolution * TempProbeCoord",
            "CacheTempProbeBase(ProbeTraceIndex)",
        ),
        (
            "RWRadianceProbeAtlasTexture[ProbeTexelCoord + TempProbeAtlasBaseCoord]",
            "RWFinalRadianceAtlasMip0[ProbeTexelCoord + TempProbeAtlasBaseCoord]",
        ),
    ] {
        bind_shader_operand(kernel, source, target)
            .map_err(|e| format!("Bind radiance gather resource {source}: {e}"))?;
    }
    Ok(())
}

/// Replace one standalone permutation guard while keeping nested preprocessor branches intact.
pub fn bind_runtime_permutation(
    kernel: &str,
    symbol: &str,
    condition: &str,
) -> Result<String, String> {
    let spans = tokens(kernel).map_err(|e| format!("Index {symbol} directives: {e}"))?;
    let word = |i| {
        spans
            .get(i)
            .map(|span: &Range<usize>| &kernel[span.clone()])
    };
    let mut matches = (0..spans.len()).filter(|&i| {
        word(i) == Some("#") && word(i + 1) == Some("if") && word(i + 2) == Some(symbol)
    });
    let begin = matches
        .next()
        .ok_or_else(|| format!("Missing #if {symbol}"))?;
    if matches.next().is_some() {
        return Err(format!("Ambiguous #if {symbol}"));
    }
    let start = spans[begin + 2].end;
    let next = spans.get(begin + 3).map_or(kernel.len(), |span| span.start);
    let gap = &kernel[start..next];
    if !gap.contains('\n')
        || gap
            .lines()
            .next()
            .is_some_and(|line| line.trim_end().ends_with('\\'))
    {
        return Err(format!("Compound condition for {symbol}"));
    }
    let mut nesting = 0;
    for i in begin + 3..spans.len() {
        if word(i) != Some("#") {
            continue;
        }
        match word(i + 1) {
            Some("if" | "ifdef" | "ifndef") => nesting += 1,
            Some("elif" | "else") if nesting == 0 => {
                return Err(format!("Unexpected alternate branch for {symbol}"));
            }
            Some("endif") if nesting == 0 => {
                let prefix = &kernel[..spans[begin].start];
                let body = &kernel[start..spans[i].start];
                let suffix = &kernel[spans[i + 1].end..];
                return Ok(format!("{prefix}if ({condition}) {{{body}}}{suffix}"));
            }
            Some("endif") => nesting -= 1,
            _ => {}
        }
    }
    Err(format!("Unclosed #if {symbol}"))
}

/// Connect the native uniform tile generator to the selected trace list and its compact output.
fn append_uniform_probe_tiles(source: &str, output: &mut Vec<u8>) -> Result<(), String> {
    let mut kernel = compute_kernel(source, "GenerateUniformProbeTraceTilesCS")
        .map_err(|e| format!("Load uniform trace tile kernel: {e}"))?;
    for (operand, binding) in [
        (
            "ProbeTraceAllocator[0]",
            "SceneOutput[ProbeTraceAllocator].x",
        ),
        ("MaxProbesToTrace", "SceneOutput[ProbeTraceAllocator].y"),
        (
            "RWProbeTraceData[ProbeTraceIndex]",
            "CachePackedTrace(ProbeTraceIndex)",
        ),
        (
            "ProbeTraceData[ProbeTraceIndex]",
            "CachePackedTrace(ProbeTraceIndex)",
        ),
        (
            "GetDistanceToCameraFromViewVectorSqr(PrimaryView.TranslatedWorldCameraOrigin - TraceData.ProbeTranslatedWorldCenter)",
            "dot(TraceData.ProbeTranslatedWorldCenter,TraceData.ProbeTranslatedWorldCenter)",
        ),
        ("ForcedUniformLevel", "asuint(ExposurePercentiles.x)"),
        ("DownsampleDistanceFromCameraSq", "ExposureLogRange.x"),
        (
            "RWProbeTraceTileAllocator[0]",
            "SceneOutput[ProbeTraceTileAllocator].x",
        ),
        (
            "RWProbeTraceTileData[GlobalTraceOffset + TraceTileIndex]",
            "SceneOutput[ProbeTraceTileData + GlobalTraceOffset + TraceTileIndex]",
        ),
    ] {
        bind_shader_operand(&mut kernel, operand, binding)
            .map_err(|e| format!("Bind uniform trace tile operand {operand}: {e}"))?;
    }
    output.extend_from_slice(b"\n#define USE_RW_PROBE_TRACE_DATA 1\n");
    output.extend_from_slice(kernel.as_bytes());
    output.extend_from_slice(b"\n#undef USE_RW_PROBE_TRACE_DATA\n#undef DEBUG_UNIFORM_TRACES\n");
    Ok(())
}

/// Link the clipmap math, history blend and six-neighbor visibility kernel from the mounted library.
pub fn lumen_radiance_gather(interpolation: &[u8], cache: &[u8]) -> Result<Vec<u8>, String> {
    let coords = FShaderDefinitions::parse(interpolation)
        .map_err(|e| format!("Index radiance clipmap helpers: {e}"))?;
    let mut output = Vec::new();
    coords
        .append(
            &mut output,
            &[
                ("GetRadianceProbeCoordFloat", &["float3", "uint"]),
                ("GetRadianceProbeCoord", &["float3", "uint"]),
                (
                    "GetProbeTranslatedWorldPositionNoOffset",
                    &["uint3", "uint"],
                ),
            ],
        )
        .map_err(|e| format!("Link radiance clipmap transform: {e}"))?;
    let definitions = FShaderDefinitions::parse(cache)
        .map_err(|e| format!("Index radiance gather history: {e}"))?;
    definitions
        .append(
            &mut output,
            &[("UpdateProbeLightingHistory", &["float3", "uint2", "float"])],
        )
        .map_err(|e| format!("Link probe history blend: {e}"))?;
    let source =
        std::str::from_utf8(cache).map_err(|e| format!("Decode mounted radiance cache: {e}"))?;
    append_uniform_probe_tiles(source, &mut output)
        .map_err(|e| format!("Link uniform probe tiles: {e}"))?;
    let mut kernel = compute_kernel(source, "FilterProbeRadianceWithGatherCS")
        .map_err(|e| format!("Extract radiance gather: {e}"))?;
    bind_radiance_probe_gather(&mut kernel)
        .map_err(|e| format!("Connect radiance source atlas: {e}"))?;
    let bound = bind_runtime_permutation(&kernel, "SPATIAL_FILTER", "CacheSpatialFilterEnabled()")
        .map_err(|e| format!("Select radiance gather permutation: {e}"))?;
    output.push(b'\n');
    output.extend_from_slice(bound.as_bytes());
    output.push(b'\n');
    Ok(output)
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
            .structure("FProbeTraceData")
            .map_err(|e| format!("Link sparse probe payload: {e}"))?,
    );
    tracing
        .append(
            &mut output,
            &[
                ("PackProbeTraceData", &["FProbeTraceData"]),
                ("PackTraceTileInfo", &["uint2", "uint", "uint"]),
                ("UnpackTraceTileInfo", &["uint2"]),
            ],
        )
        .map_err(|e| format!("Link probe trace encoder: {e}"))?;
    let decoder = tracing
        .definition("GetProbeTraceDataNoOffset", Some(&["float4"]))
        .map_err(|e| format!("Link probe trace decoder: {e}"))?;
    let mut decoder = std::str::from_utf8(decoder)
        .map_err(|e| format!("Decode probe trace helper: {e}"))?
        .to_owned();
    bind_shader_operand(
        &mut decoder,
        "BitFieldExtractU32(PackedW, 3, 24)",
        "((PackedW>>24u)&7u)",
    )
    .map_err(|e| format!("Bind probe clipmap field: {e}"))?;
    output.push(b'\n');
    output.extend_from_slice(decoder.as_bytes());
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

/// Link the mounted Filmic transform, three-way grading and sRGB output functions.
pub fn filmic_lut(
    aces: &[u8],
    curve: &[u8],
    common: &[u8],
    combine: &[u8],
    tonemap: &[u8],
) -> Result<Vec<u8>, String> {
    let matrices = std::str::from_utf8(aces).map_err(|e| format!("Decode ACES primaries: {e}"))?;
    let mut out = Vec::new();
    group(
        &mut out,
        matrices,
        "static const float3x3 AP0_2_XYZ_MAT =",
        "static const float3x3 XYZ_2_Rec2020_MAT =",
    )
    .map_err(|e| format!("Find ACES color matrices: {e}"))?;
    group(
        &mut out,
        matrices,
        "static const float3x3 D65_2_D60_CAT =",
        "static const float3x3 CAM16_2_XYZ_MAT =",
    )
    .map_err(|e| format!("Read chromatic adaptation: {e}"))?;
    let functions =
        FShaderDefinitions::parse(aces).map_err(|e| format!("Index ACES color functions: {e}"))?;
    functions
        .append(
            &mut out,
            &[
                ("xyY_2_XYZ", &["float3"]),
                ("ChromaticAdaptation", &["float2", "float2"]),
                ("rgb_2_saturation", &["float3"]),
                ("rgb_2_hue", &["float3"]),
                ("center_hue", &["float", "float"]),
                ("glow_fwd", &["float", "float", "float"]),
                ("sigmoid_shaper", &["float"]),
            ],
        )
        .map_err(|e| format!("Link ACES glow and red modifier: {e}"))?;
    out.push(b'\n');
    out.extend_from_slice(
        functions
            .definition("rgb_2_yc", None)
            .map_err(|e| format!("Load ACES brightness: {e}"))?,
    );
    let correction =
        FShaderDefinitions::parse(combine).map_err(|e| format!("Index grading operators: {e}"))?;
    out.push(b'\n');
    out.extend_from_slice(
        correction
            .definition("ColorCorrect", None)
            .map_err(|e| format!("Find grading operator: {e}"))?,
    );
    out.push(b'\n');
    let apply = correction
        .definition("ColorCorrectAll", None)
        .map_err(|e| format!("Select grading ranges: {e}"))?;
    let start = apply
        .iter()
        .position(|&v| v == b'{')
        .ok_or("Missing color correction body")?
        + 1;
    out.extend_from_slice(&apply[..start]);
    for (range, suffix) in ["", "Shadows", "Midtones", "Highlights"].iter().enumerate() {
        for (index, op) in ["Saturation", "Contrast", "Gamma", "Gain", "Offset"]
            .iter()
            .enumerate()
        {
            let row = range * 5 + index;
            out.extend_from_slice(
                format!("\nfloat4 Color{op}{suffix}=ReadCorrectionRow({row});").as_bytes(),
            );
        }
    }
    for (channel, limit) in ["ShadowsMax", "HighlightsMin", "HighlightsMax"]
        .iter()
        .enumerate()
    {
        out.extend_from_slice(
            format!("\nfloat ColorCorrection{limit}=ReadCorrectionRow(20)[{channel}];").as_bytes(),
        );
    }
    out.extend_from_slice(&apply[start..]);
    out.extend_from_slice(b"\nstatic const FGradingSpace WorkingColorSpace={mul(XYZ_2_sRGB_MAT,mul(D60_2_D65_CAT,AP1_2_XYZ_MAT))};\n");
    for (file, name, args) in [
        (curve, "PlanckianLocusChromaticity", &["float"][..]),
        (curve, "D_IlluminantChromaticity", &["float"][..]),
        (curve, "PlanckianIsothermal", &["float", "float"][..]),
        (
            curve,
            "WhiteBalance",
            &["float3", "float", "float", "bool", "float3x3", "float3x3"][..],
        ),
        (
            common,
            "UnwrappedTexture3DSample",
            &["Texture2D", "SamplerState", "float3", "float", "float"][..],
        ),
        (curve, "FilmToneMap", &["half3"][..]),
        (common, "ColorCorrection", &["half3"][..]),
        (combine, "ComputeFilmColorNoGamma", &["float3"][..]),
        (tonemap, "ColorLookupTable", &["half3"][..]),
        (tonemap, "GrainFromUV", &["float4"][..]),
    ] {
        let defs = FShaderDefinitions::parse(file)
            .map_err(|e| format!("Index Filmic operator {name}: {e}"))?;
        let body = defs
            .conditional(name, args)
            .map_err(|e| format!("Extract {name}: {e}"))?;
        out.push(b'\n');
        out.extend_from_slice(body);
    }
    let source = std::str::from_utf8(combine).map_err(|e| format!("Decode LUT transform: {e}"))?;
    out.extend_from_slice(b"\nfloat3 ExpandLutGamut(float3 ColorAP1,float3x3 AP1_2_sRGB){\n");
    group(
        &mut out,
        source,
        "float  LumaAP1 =",
        "ColorAP1 = ColorCorrectAll",
    )
    .map_err(|e| format!("Select gamut expansion: {e}"))?;
    out.extend_from_slice(b"return ColorAP1;\n}\n");
    Ok(out)
}

/// Bind the mounted desktop preset table, implementation and pixel entry to the screen pass.
pub fn fxaa(shader: &[u8], library: &[u8]) -> Result<Vec<u8>, String> {
    let source = std::str::from_utf8(shader).map_err(|e| format!("Decode FXAA source: {e}"))?;
    let mut output = Vec::new();
    let desktop = source
        .find("#elif FXAA_PRESET == 0")
        .ok_or("Missing desktop FXAA preset table")?;
    let table = &source[desktop..];
    let end = table.find("#endif").ok_or("Incomplete FXAA preset table")?;
    output.extend_from_slice(b"#if FXAA_MOBILE\n");
    output.extend_from_slice(&table.as_bytes()[..end]);
    output.extend_from_slice(b"#endif\n");
    output.extend_from_slice(library);
    output.extend_from_slice(
        br#"
#define fxaaConsoleRcpFrameOpt (float4(-Input_ExtentInverse,Input_ExtentInverse)*0.5)
#define fxaaConsoleRcpFrameOpt2 (float4(-Input_ExtentInverse,Input_ExtentInverse)*2.0)
#define fxaaConsole360RcpFrameOpt2 float4(0,0,0,0)
#define fxaaConsole360ConstDir float4(0,0,0,0)
[RootSignature(FXAA_ROOT)]
"#,
    );
    let definitions =
        FShaderDefinitions::parse(shader).map_err(|e| format!("Index FXAA pass: {e}"))?;
    let pixel = definitions
        .extract("FxaaPS", None, true)
        .map_err(|e| format!("Link desktop FXAA pass: {e}"))?;
    output.extend_from_slice(pixel);
    output.push(b'\n');
    Ok(output)
}

/// Select the mounted screen-space sampling helpers for desktop scaling.
pub fn upscale(shader: &[u8], sampling: &[u8]) -> Result<Vec<u8>, String> {
    let source = std::str::from_utf8(shader).map_err(|e| format!("Decode upscale library: {e}"))?;
    let sampling =
        std::str::from_utf8(sampling).map_err(|e| format!("Decode Catmull-Rom library: {e}"))?;
    let mut out = Vec::new();
    group(
        &mut out,
        source,
        "#define UPSCALE_METHOD_NEAREST",
        "#define METHOD_SET_SIMPLE",
    )
    .map_err(|e| format!("Find desktop method IDs: {e}"))?;
    group(
        &mut out,
        sampling,
        "#define BICUBIC_CATMULL_ROM_SAMPLES",
        "MaterialFloat4 Texture2DSampleBicubic",
    )
    .map_err(|e| format!("Find cubic kernel: {e}"))?;
    group(
        &mut out,
        source,
        "float Luma(float3 Color)",
        "float4 ProcessAlpha(",
    )
    .map_err(|e| format!("Find spatial filter implementations: {e}"))?;
    Ok(out)
}

/// Link the desktop authoring blend independently from optional overlay depth output.
pub fn authoring_overlay(shader: &[u8]) -> Result<Vec<u8>, String> {
    let source = std::str::from_utf8(shader).map_err(|e| format!("Decode authoring blend: {e}"))?;
    let mut out =
        b"float3 BlendAuthoringOverlay(float4 SceneColor,float4 Overlay){\nfloat4 OutColor=0;\n"
            .to_vec();
    group(&mut out, source, "if (any(Overlay != 0))", "FLATTEN")
        .map_err(|e| format!("Locate overlay coverage: {e}"))?;
    out.extend_from_slice(b"return OutColor.rgb;\n}\n");
    Ok(out)
}

/// Extract the sample-frequency scene depth population entry from the mounted editor shader.
pub fn populate_depth(shader: &[u8]) -> Result<Vec<u8>, String> {
    let definitions =
        FShaderDefinitions::parse(shader).map_err(|e| format!("Index editor depth shader: {e}"))?;
    let entry = definitions
        .extract("MainPopulateSceneDepthPS", None, true)
        .map_err(|e| format!("Bind editor depth entry: {e}"))?;
    Ok(entry.to_vec())
}
