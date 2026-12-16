use crate::Outcome;
use std::{fs, path::Path};

/// Check independent tests and localized safety annotations.
pub fn source(text: &str, engine: bool) -> Outcome<()> {
    let mut previous = "";
    let mut before = "";
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        let compact = line.split_whitespace().collect::<String>();
        if engine && (compact.starts_with("#[test]") || compact.starts_with("#[cfg(test)]")) {
            return Err(format!("Test inside Engine at line {}", i + 1));
        }
        let code = line.split('"').next().unwrap_or_default();
        if code.starts_with("let ") && code.ends_with('=') && previous.starts_with("// SAFETY: ") {
            continue;
        }
        if !code.starts_with("//")
            && (code.starts_with("unsafe ") || code.contains(" unsafe {"))
            && !(previous.starts_with("// SAFETY: ") && before == "#[allow(unsafe_code)]")
        {
            return Err(format!(
                "Missing local safety justification at line {}",
                i + 1
            ));
        }
        before = previous;
        previous = line;
    }
    Ok(())
}

/// Identify runtime EQS scoring nodes in the engine's EnvironmentQuery hierarchy.
pub fn is_environment_query_source(path: &Path) -> bool {
    path.parent().is_some_and(|parent| {
        parent.ends_with("Engine/Source/Runtime/AIModule/Private/EnvironmentQuery/Tests")
    }) && path.extension().is_some_and(|ext| ext == "rs")
        && path
            .file_stem()
            .and_then(|name| name.to_str())
            .and_then(|stem| stem.strip_prefix("EnvQueryTest_"))
            .is_some_and(|node| !node.is_empty() && node.bytes().all(|v| v.is_ascii_alphanumeric()))
}

/// Count nested sources up to the next package boundary.
fn scan(dir: &Path, engine: bool) -> Outcome<usize> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read {}: {e}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to enumerate {}: {e}", dir.display()))?;
    let package = dir.join("Cargo.toml").is_file();
    if engine
        && (dir.ends_with("tests") || dir.ends_with("Tests"))
        && (entries.is_empty()
            || entries.iter().any(|entry| {
                !is_environment_query_source(&entry.path()) || !entry.path().is_file()
            }))
    {
        return Err(format!("Test directory inside Engine: {}", dir.display()));
    }
    let mut count = 0;
    for entry in entries {
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| format!("Failed to inspect {}: {e}", path.display()))?;
        if kind.is_symlink() {
            return Err(format!("Unexpected symlink {}", path.display()));
        }
        if kind.is_dir() {
            count += scan(&path, engine)
                .map_err(|e| format!("Failed to audit {}: {e}", path.display()))?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
            source(&text, engine).map_err(|e| format!("{}: {e}", path.display()))?;
            count += 1;
        }
    }
    Ok(if package { 0 } else { count })
}

/// Keep all engine and test sources inside auditable packages.
pub fn workspace(root: &Path) -> Outcome<()> {
    for name in ["Engine", "Tests"] {
        let count = scan(&root.join(name), name == "Engine")
            .map_err(|e| format!("{name} audit failed: {e}"))?;
        if count != 0 {
            return Err(format!("{count} sources outside crates in {name}"));
        }
    }
    Ok(())
}
