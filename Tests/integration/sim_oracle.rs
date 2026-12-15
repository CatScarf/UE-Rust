use std::collections::BTreeMap;
use std::path::Path;

/// Parse a white-box snapshot file of `key=word,word,...` lines.
fn parse_snapshot(path: &Path) -> Result<BTreeMap<String, Vec<u32>>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Read oracle snapshot {}: {e}", path.display()))?;
    let mut entries = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("Snapshot line {} has no '='", index + 1))?;
        let mut words = Vec::new();
        for word in value.split(',') {
            let word = word.trim();
            if word.is_empty() {
                continue;
            }
            let word = word.strip_prefix("0x").unwrap_or(word);
            let parsed = u32::from_str_radix(word, 16)
                .map_err(|e| format!("Snapshot line {} word {word}: {e}", index + 1))?;
            words.push(parsed);
        }
        entries.insert(key.trim().to_string(), words);
    }
    Ok(entries)
}

/// Compare expected white-box words with an optional external oracle snapshot.
pub fn check_entries(file_name: &str, expected: &[(&str, Vec<u32>)]) -> Result<(), String> {
    let Some(root) = std::env::var_os("UE_SIM_ORACLE_DIR") else {
        return Ok(());
    };
    let path = Path::new(&root).join(file_name);
    if !path.exists() {
        return Ok(());
    }
    let snapshot = parse_snapshot(&path)?;
    for (key, expected_words) in expected {
        let actual = snapshot
            .get(*key)
            .ok_or_else(|| format!("Oracle snapshot {file_name} is missing key {key}"))?;
        if actual != expected_words {
            return Err(format!(
                "Oracle snapshot {file_name} key {key} differs: expected {expected_words:?}, got {actual:?}"
            ));
        }
    }
    Ok(())
}
