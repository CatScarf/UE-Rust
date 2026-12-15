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
        // Explicit input qualifiers do not change the HLSL overload.
        if words.get(cursor) == Some(&"in") {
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
