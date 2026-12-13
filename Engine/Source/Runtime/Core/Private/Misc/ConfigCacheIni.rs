use std::{fs, io::Write, path::Path};

#[derive(Debug, PartialEq)]
pub struct FConfigFile {
    text: String,
}

impl FConfigFile {
    /// Preserve the original UTF-8 representation, BOM, line endings and comments.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let text =
            std::str::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 configuration: {e}"))?;
        if text.contains('\0') {
            return Err("Embedded NUL in configuration".into());
        }
        Ok(Self {
            text: text.to_owned(),
        })
    }

    /// Open a native project configuration layer.
    pub fn read(path: &Path) -> Result<Self, String> {
        let bytes =
            fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::parse(&bytes).map_err(|e| format!("Failed to load {}: {e}", path.display()))
    }

    /// Resolve scalar assignments and ordered array operations for a single key.
    pub fn values<'a>(&'a self, section: &str, key: &str) -> Vec<&'a str> {
        self.entries(section, key, false)
    }

    /// Return successive unprefixed entries from a standalone configuration document.
    pub fn repeated<'a>(&'a self, section: &str, key: &str) -> Vec<&'a str> {
        self.entries(section, key, true)
    }

    /// Apply layer commands while respecting the selected scalar or array assignment mode.
    fn entries<'a>(&'a self, section: &str, key: &str, repeated: bool) -> Vec<&'a str> {
        let mut active = false;
        let mut result = Vec::new();
        for raw in self.text.trim_start_matches('\u{feff}').lines() {
            let line = raw.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                active = name == section;
                continue;
            }
            if !active || line.starts_with(';') {
                continue;
            }
            let Some((left, right)) = line.split_once('=') else {
                continue;
            };
            let left = left.trim_end();
            let (op, field) = if left.starts_with(['+', '-', '.', '!', '^']) {
                (&left[..1], left[1..].trim_start())
            } else {
                ("", left)
            };
            if !field.eq_ignore_ascii_case(key) {
                continue;
            }
            let raw = right.trim();
            let value = raw
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(raw);
            match op {
                "!" | "^" => result.clear(),
                "-" => {
                    if let Some(i) = result.iter().rposition(|&s| s == value) {
                        result.remove(i);
                    }
                }
                "+" if result.contains(&value) => {}
                "" if !repeated && !result.is_empty() => {
                    let last = result.len() - 1;
                    result[last] = value;
                }
                _ => result.push(value),
            }
        }
        result
    }

    /// Resolve the startup map from the project engine configuration.
    pub fn startup_map(&self) -> Option<&str> {
        self.values(
            "/Script/EngineSettings.GameMapsSettings",
            "EditorStartupMap",
        )
        .last()
        .copied()
        .filter(|s| !s.is_empty())
    }

    /// Resolve the game map package independently of the editor's startup level.
    pub fn game_default_map(&self) -> Option<&str> {
        self.values("/Script/EngineSettings.GameMapsSettings", "GameDefaultMap")
            .last()
            .and_then(|value| value.split('.').next())
            .filter(|s| !s.is_empty())
    }

    /// Replace a single unambiguous scalar without reformatting any other line.
    pub fn replace_scalar(&mut self, section: &str, key: &str, value: &str) -> Result<(), String> {
        if value.contains(['\r', '\n', '\0']) {
            return Err("Expected one scalar line".into());
        }
        let mut active = false;
        let mut at = 0;
        let mut range = None;
        for raw in self.text.split_inclusive('\n') {
            let line = raw.trim_start_matches('\u{feff}').trim();
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                active = name == section;
            } else if active
                && let Some((field, _)) = line.split_once('=')
                && field.trim_end().eq_ignore_ascii_case(key)
            {
                if range.is_some() {
                    return Err(format!("Duplicate scalar {section}.{key}"));
                }
                let start = raw.find('=').ok_or("Missing scalar delimiter")? + 1;
                range = Some(at + start..at + raw.trim_end_matches(['\n', '\r']).len());
            }
            at += raw.len();
        }
        self.text.replace_range(
            range.ok_or_else(|| format!("Missing scalar {section}.{key}"))?,
            value,
        );
        Ok(())
    }

    /// Verify a new configuration file after writing all preserved text.
    pub fn save_as(&self, path: &Path) -> Result<(), String> {
        let mut file = fs::File::create_new(path)
            .map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
        file.write_all(self.text.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("Failed to save configuration: {e}"))?;
        drop(file);
        if Self::read(path).map_err(|e| format!("Failed to reopen configuration: {e}"))? != *self {
            return Err(format!("Configuration mismatch for {}", path.display()));
        }
        Ok(())
    }
}
