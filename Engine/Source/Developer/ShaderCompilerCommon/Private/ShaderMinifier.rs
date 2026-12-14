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
        if words.get(cursor) != Some(parameter) {
            return false;
        }
        cursor += 2;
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

    /// Find a unique function body after filtering overloads by the requested parameter types.
    fn definition(&self, entry: &str, parameters: Option<&[&str]>) -> Result<&'a [u8], String> {
        let Self {
            bytes,
            spans,
            words,
        } = self;
        let mut selected = None;
        for (i, head) in words.windows(3).enumerate() {
            if head[1] != entry
                || head[2] != "("
                || !matches!(
                    head[0],
                    "void"
                        | "float"
                        | "float2"
                        | "float3"
                        | "float4"
                        | "half"
                        | "half2"
                        | "half3"
                        | "half4"
                )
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
                    "#" => return Err(format!("Directive in {entry} requires full preprocessing")),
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
