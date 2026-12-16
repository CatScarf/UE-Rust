/// Join two strings with a separator and optional prefix and suffix.
pub fn join_two(
    a: &str,
    b: &str,
    separator: &str,
    prefix: Option<&str>,
    suffix: Option<&str>,
) -> String {
    let mut out = String::with_capacity(
        prefix.map_or(0, str::len)
            + a.len()
            + separator.len()
            + b.len()
            + suffix.map_or(0, str::len),
    );
    if let Some(p) = prefix {
        out.push_str(p);
    }
    out.push_str(a);
    out.push_str(separator);
    out.push_str(b);
    if let Some(s) = suffix {
        out.push_str(s);
    }
    out
}

/// Join a slice of strings with a separator and optional prefix and suffix.
pub fn join_strings<S: AsRef<str>>(
    strings: &[S],
    separator: &str,
    prefix: Option<&str>,
    suffix: Option<&str>,
) -> String {
    if strings.is_empty() {
        let mut empty = String::new();
        if let Some(p) = prefix {
            empty.push_str(p);
        }
        if let Some(s) = suffix {
            empty.push_str(s);
        }
        return empty;
    }
    let body_len: usize = strings.iter().map(|s| s.as_ref().len()).sum();
    let total = prefix.map_or(0, str::len)
        + body_len
        + separator.len() * strings.len().saturating_sub(1)
        + suffix.map_or(0, str::len);
    let mut out = String::with_capacity(total);
    if let Some(p) = prefix {
        out.push_str(p);
    }
    for (idx, item) in strings.iter().enumerate() {
        if idx > 0 {
            out.push_str(separator);
        }
        out.push_str(item.as_ref());
    }
    if let Some(s) = suffix {
        out.push_str(s);
    }
    out
}

/// Find the first ASCII case-insensitive occurrence of needle inside haystack.
fn find_ignore_ascii_case(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return None;
    }
    for i in 0..=(h.len() - n.len()) {
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

/// Split a string into non-empty parts using an ASCII case-insensitive separator.
pub fn split_string(input: &str, separator: &str, out_parts: &mut Vec<String>) -> bool {
    let original_len = out_parts.len();
    let mut views = Vec::new();
    split_string_view(input, separator, &mut views);
    out_parts.extend(views.into_iter().map(str::to_string));
    out_parts.len() > original_len
}

/// Split a string slice into borrowed views using an ASCII case-insensitive separator.
pub fn split_string_view<'a>(
    input: &'a str,
    separator: &str,
    out_parts: &mut Vec<&'a str>,
) -> bool {
    let original_len = out_parts.len();
    if separator.is_empty() {
        if !input.is_empty() {
            out_parts.push(input);
        }
        return out_parts.len() > original_len;
    }
    let mut remaining = input;
    while let Some(idx) = find_ignore_ascii_case(remaining, separator) {
        out_parts.push(&remaining[..idx]);
        remaining = &remaining[idx + separator.len()..];
    }
    if !remaining.is_empty() {
        out_parts.push(remaining);
    }
    out_parts.len() > original_len
}

/// Format a RigVM template notation string such as "MyTemplate(float,bool,float)".
pub fn make_template_notation<S: AsRef<str>>(
    template_name: &str,
    argument_notations: &[S],
) -> String {
    let joined = join_strings(argument_notations, ",", Some("("), Some(")"));
    let mut out = String::with_capacity(template_name.len() + joined.len());
    out.push_str(template_name);
    out.push_str(&joined);
    out
}

/// Split a '|' delimited node path at its first separator.
pub fn split_node_path_at_start(node_path: &str) -> Option<(&str, &str)> {
    node_path.split_once('|')
}

/// Split a '|' delimited node path at its last separator.
pub fn split_node_path_at_end(node_path: &str) -> Option<(&str, &str)> {
    node_path.rsplit_once('|')
}

/// Split a '|' delimited node path into all segments.
pub fn split_node_path(node_path: &str, parts: &mut Vec<String>) -> bool {
    split_string(node_path, "|", parts)
}

/// Join two node path segments with '|'.
pub fn join_node_path(left: &str, right: &str) -> String {
    format!("{left}|{right}")
}

/// Join multiple node path segments with '|'.
pub fn join_node_path_parts<S: AsRef<str>>(parts: &[S]) -> String {
    join_strings(parts, "|", None, None)
}

/// Split a '.' delimited pin path at its first separator.
pub fn split_pin_path_at_start(pin_path: &str) -> Option<(&str, &str)> {
    pin_path.split_once('.')
}

/// Split a '.' delimited pin path at its last separator.
pub fn split_pin_path_at_end(pin_path: &str) -> Option<(&str, &str)> {
    pin_path.rsplit_once('.')
}

/// Split a '.' delimited pin path into owned segments.
pub fn split_pin_path(pin_path: &str, parts: &mut Vec<String>) -> bool {
    split_string(pin_path, ".", parts)
}

/// Split a '.' delimited pin path into borrowed segments.
pub fn split_pin_path_view<'a>(pin_path: &'a str, parts: &mut Vec<&'a str>) -> bool {
    split_string_view(pin_path, ".", parts)
}

/// Join two pin path segments with '.'.
pub fn join_pin_path(left: &str, right: &str) -> String {
    format!("{left}.{right}")
}

/// Join multiple pin path segments with '.'.
pub fn join_pin_path_parts<S: AsRef<str>>(parts: &[S]) -> String {
    join_strings(parts, ".", None, None)
}

/// Join name-value parts into a parenthesized default value string.
pub fn join_default_value<S: AsRef<str>>(parts: &[S]) -> String {
    join_strings(parts, ",", Some("("), Some(")"))
}

/// Split a parenthesized RigVM default value string into top-level comma-delimited entries.
pub fn split_default_value(default_value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let bytes = default_value.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'(' || bytes[bytes.len() - 1] != b')' {
        return parts;
    }
    let content = &default_value[1..default_value.len() - 1];
    let mut brace_count: i32 = 0;
    let mut quote_count: i32 = 0;
    let mut escaped = false;
    let mut current_part = String::with_capacity(content.len());
    let mut last_part_start = 0usize;

    for (byte_idx, ch) in content.char_indices() {
        if ch == ' ' && quote_count == 0 {
            continue;
        }
        if escaped {
            escaped = false;
            current_part.push(ch);
            continue;
        }
        if quote_count > 0 {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quote_count = 0;
            }
        } else if ch == '"' {
            quote_count = 1;
        }

        if ch == '(' {
            if quote_count == 0 {
                brace_count += 1;
            }
        } else if ch == ')' {
            if quote_count == 0 {
                brace_count = (brace_count - 1).max(0);
            }
        } else if ch == ',' && brace_count == 0 && quote_count == 0 {
            parts.push(std::mem::take(&mut current_part));
            last_part_start = byte_idx + 1;
            continue;
        }
        current_part.push(ch);
    }

    if !content.is_empty() {
        parts.push(content[last_part_start..].trim().to_string());
    }
    parts
}

/// Escape special characters and wrap a default value string in double quotes.
pub fn quote_default_value(default_value: &str) -> String {
    let mut out = String::with_capacity(default_value.len() + 2);
    out.push('"');
    for ch in default_value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Parse an ImportText-compatible double-quoted string with backslash escapes.
fn parse_quoted_string(input: &str) -> Option<(String, usize)> {
    let mut chars = input.char_indices();
    let (_, first) = chars.next()?;
    if first != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Some((out, idx + 1)),
            '\\' => {
                let (_, esc) = chars.next()?;
                match esc {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    '\'' => out.push('\''),
                    other => out.push(other),
                }
            }
            '\n' | '\r' => return None,
            other => out.push(other),
        }
    }
    None
}

/// Unescape backslash sequences inside an unquoted fallback string.
fn replace_escaped_chars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\'') => out.push('\''),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Reverse quote_default_value by decoding quotes and escapes matching UE 6 UnquoteDefaultValue.
pub fn unquote_default_value(default_value: &str) -> String {
    if default_value.len() >= 2 && default_value.starts_with('"') && default_value.ends_with('"') {
        if let Some((decoded, read_len)) = parse_quoted_string(default_value)
            && read_len == default_value.len()
        {
            return decoded;
        }
        return replace_escaped_chars(&default_value[1..default_value.len() - 1]);
    }
    default_value.trim_matches('"').to_string()
}

/// Sanitize an identifier in place according to UE 6 RigVMStringUtils::SanitizeName rules.
pub fn sanitize_name(
    name: &mut String,
    allow_period: bool,
    allow_space: bool,
    max_name_length: usize,
    allow_dash: bool,
) {
    let mut sanitized = String::with_capacity(name.len());
    for (idx, ch) in name.chars().enumerate() {
        let good = ch.is_alphabetic()
            || ch == '_'
            || (allow_dash && ch == '-')
            || (allow_period && ch == '.')
            || (allow_space && ch == ' ')
            || (idx > 0 && ch.is_ascii_digit());
        sanitized.push(if good { ch } else { '_' });
    }
    if sanitized.chars().count() > max_name_length {
        sanitized = sanitized.chars().take(max_name_length).collect();
    }
    *name = sanitized;
}

/// Compute CamelCase word break boundaries matching UE 6 CamelCaseBreakIterator.
fn camel_case_breaks(text: &str) -> Vec<usize> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let mut breaks = Vec::new();
    for i in 1..chars.len() {
        let prev = chars[i - 1].1;
        let curr = chars[i].1;
        let next = chars.get(i + 1).map(|(_, c)| *c);
        let boundary = (prev == '_' && curr != '_')
            || (prev.is_lowercase() && curr.is_uppercase())
            || (prev.is_alphabetic() && curr.is_ascii_digit())
            || (prev.is_ascii_digit() && curr.is_alphabetic())
            || (prev.is_uppercase() && curr.is_uppercase() && next.is_some_and(char::is_lowercase));
        if boundary {
            breaks.push(chars[i].0);
        }
    }
    breaks.push(text.len());
    breaks
}

/// Convert a CamelCase or space-separated identifier into snake_case matching MakeSnakeName.
pub fn make_snake_name(name: &str, lower_case: bool) -> String {
    let replaced = name.replace(' ', "_");
    let breaks = camel_case_breaks(&replaced);
    let mut snake = String::with_capacity(replaced.len() + 10);
    let mut prev = 0usize;
    for end in breaks {
        let orig_len = snake.len();
        if orig_len > 0 && !snake.ends_with('_') {
            snake.push('_');
        }
        snake.push_str(&replaced[prev..end]);
        while snake.len() > orig_len && snake.ends_with('_') {
            snake.pop();
        }
        prev = end;
    }
    if lower_case {
        snake.to_lowercase()
    } else {
        snake
    }
}
