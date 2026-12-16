/// Script highlight tag with RGBA color and display name matching UE `FNiagaraScriptHighlight`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraScriptHighlight {
    pub color: [f32; 4],
    pub display_name: String,
}

impl Default for FNiagaraScriptHighlight {
    /// Default to transparent `[0, 0, 0, 0]` matching `FLinearColor::Transparent`.
    fn default() -> Self {
        Self {
            color: [0.0, 0.0, 0.0, 0.0],
            display_name: String::new(),
        }
    }
}

impl FNiagaraScriptHighlight {
    /// Return true when color is non-transparent and display name is non-empty (`IsValid`).
    pub fn is_valid(&self) -> bool {
        self.color != [0.0, 0.0, 0.0, 0.0] && !self.display_name.is_empty()
    }

    /// Serialize highlights into a condensed JSON array matching `ArrayToJson`.
    pub fn array_to_json(highlights: &[Self]) -> String {
        let mut out = String::from("[");
        for (idx, h) in highlights.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let escaped = h.display_name.replace('\\', "\\\\").replace('"', "\\\"");
            out.push_str(&format!(
                "{{\"Color\":{{\"R\":{},\"G\":{},\"B\":{},\"A\":{}}},\"DisplayName\":\"{}\"}}",
                h.color[0], h.color[1], h.color[2], h.color[3], escaped
            ));
        }
        out.push(']');
        out
    }

    /// Parse condensed highlight JSON array produced by `array_to_json` (`JsonToArray`).
    pub fn json_to_array(json: &str) -> Vec<Self> {
        let mut out = Vec::new();
        for chunk in json.split("{\"Color\":") {
            if !chunk.contains("\"DisplayName\":\"") {
                continue;
            }
            let r = parse_json_f32(chunk, "\"R\":");
            let g = parse_json_f32(chunk, "\"G\":");
            let b = parse_json_f32(chunk, "\"B\":");
            let a = parse_json_f32(chunk, "\"A\":");
            let name = parse_json_str(chunk, "\"DisplayName\":\"");
            if let (Some(r), Some(g), Some(b), Some(a), Some(display_name)) = (r, g, b, a, name) {
                out.push(Self {
                    color: [r, g, b, a],
                    display_name,
                });
            }
        }
        out
    }
}

/// Extract a numeric `f32` value immediately following `key` in a flat JSON slice.
fn parse_json_f32(slice: &str, key: &str) -> Option<f32> {
    let start = slice.find(key)? + key.len();
    let rest = &slice[start..];
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    rest[..end].trim().parse::<f32>().ok()
}

/// Extract a string value immediately following `key` in a flat JSON slice.
fn parse_json_str(slice: &str, key: &str) -> Option<String> {
    let start = slice.find(key)? + key.len();
    let rest = &slice[start..];
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}
