/// Validate the trimmed actor label in Windows TCHAR units.
pub fn validate_actor_label(label: &str) -> Result<&str, String> {
    let label = label.trim();
    if label.is_empty() {
        return Err("Actor names cannot be empty".into());
    }
    if label.encode_utf16().count() >= 1024 {
        return Err("Actor labels must be shorter than 1024 UTF-16 units".into());
    }
    if label.eq_ignore_ascii_case("None") {
        return Err("None is reserved for unnamed objects".into());
    }
    Ok(label)
}
