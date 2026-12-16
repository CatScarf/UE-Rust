use std::{fs, io::Write, path::Path};

#[derive(Debug, Default, PartialEq)]
pub struct FConfigFile {
    text: String,
}

pub struct FConfigStruct<'a>(std::collections::BTreeMap<&'a str, &'a str>);

impl<'a> FConfigStruct<'a> {
    /// Access optional members without treating a missing property as a malformed value.
    pub fn member(&self, key: &str) -> Option<&'a str> {
        self.0.get(key).copied()
    }

    /// Parse balanced records within an array of exported structs.
    pub fn array(raw: &'a str) -> Result<Vec<Self>, String> {
        Self::records(raw)?
            .into_iter()
            .enumerate()
            .map(|(index, record)| {
                Self::parse(record).map_err(|e| format!("Config record {index}: {e}"))
            })
            .collect()
    }

    /// Read a map from object paths to exported structures without flattening nested arrays.
    pub fn object_map(raw: &'a str) -> Result<Vec<(&'a str, Self)>, String> {
        let records = Self::records(raw).map_err(|e| format!("Read config map: {e}"))?;
        let mut pairs = Vec::with_capacity(records.len());
        for (index, record) in records.into_iter().enumerate() {
            let body = &record[1..record.len() - 1];
            let mut quoted = false;
            let separator = body
                .char_indices()
                .find_map(|(at, c)| {
                    if c == '"' && !body[..at].ends_with('\\') {
                        quoted = !quoted;
                    }
                    (c == ',' && !quoted).then_some(at)
                })
                .ok_or_else(|| format!("Missing map value at entry {index}"))?;
            let name = body[..separator].trim().trim_matches('"');
            if name.is_empty() {
                return Err(format!("Empty object key at entry {index}"));
            }
            let value = Self::parse(&body[separator + 1..])
                .map_err(|e| format!("Read map value for {name}: {e}"))?;
            pairs.push((name, value));
        }
        Ok(pairs)
    }

    /// Split the outer collection only at complete balanced parenthesized records.
    fn records(raw: &'a str) -> Result<Vec<&'a str>, String> {
        let body = raw
            .trim()
            .strip_prefix('(')
            .and_then(|v| v.strip_suffix(')'))
            .ok_or("Expected config array")?;
        let mut values = Vec::new();
        let mut depth = 0usize;
        let mut quoted = false;
        let mut start = 0;
        for (i, c) in body.char_indices() {
            match c {
                '"' if !body[..i].ends_with('\\') => quoted = !quoted,
                _ if quoted => {}
                '(' => {
                    if depth == 0 {
                        start = i
                    }
                    depth += 1
                }
                ')' => {
                    depth = depth.checked_sub(1).ok_or("Array parenthesis mismatch")?;
                    if depth == 0 {
                        values.push(&body[start..=i]);
                    }
                }
                _ if depth == 0 && c != ',' && !c.is_whitespace() => {
                    return Err(format!("Unexpected config array token at {i}"));
                }
                _ => {}
            }
        }
        if depth != 0 || quoted {
            return Err("Unterminated array value".into());
        }
        Ok(values)
    }

    /// Split an Unreal config tuple without splitting nested structs or quoted values.
    pub fn parse(raw: &'a str) -> Result<Self, String> {
        let text = raw
            .trim()
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .ok_or_else(|| format!("Invalid config tuple {raw}"))?;
        let mut result = std::collections::BTreeMap::new();
        if text.trim().is_empty() {
            return Ok(Self(result));
        }
        let mut quoted = false;
        let mut nesting = 0usize;
        let mut start = 0;
        for (index, c) in text
            .char_indices()
            .chain(std::iter::once((text.len(), ',')))
        {
            match c {
                '"' if !text[..index].ends_with('\\') => quoted = !quoted,
                _ if quoted => {}
                '(' => nesting += 1,
                ')' => nesting = nesting.checked_sub(1).ok_or("Unbalanced config tuple")?,
                ',' if nesting == 0 => {
                    let entry = text[start..index].trim();
                    let (key, value) = entry
                        .split_once('=')
                        .ok_or_else(|| format!("Invalid config field {entry}"))?;
                    result.insert(key.trim(), value.trim().trim_matches('"'));
                    start = index + 1;
                }
                _ => {}
            }
        }
        if quoted || nesting != 0 {
            return Err(format!("Incomplete config mapping {raw}"));
        }
        Ok(Self(result))
    }

    /// Require a nonempty member for serialized mapping identifiers.
    pub fn get(&self, key: &str) -> Result<&'a str, String> {
        self.0
            .get(key)
            .copied()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("Missing config {key}"))
    }

    /// Accept native boolean values and omitted false flags.
    pub fn flag(&self, key: &str) -> Result<bool, String> {
        match self.0.get(key).copied() {
            Some(v) if v.eq_ignore_ascii_case("true") || v == "1" => Ok(true),
            Some(v) if v.eq_ignore_ascii_case("false") || v == "0" => Ok(false),
            None => Ok(false),
            Some(other) => Err(format!("Invalid {key} value {other}")),
        }
    }

    /// Parse optional scalar members including the engine's float suffix.
    pub fn scalar(&self, key: &str, default: f32) -> Result<f32, String> {
        let Some(value) = self.0.get(key) else {
            return Ok(default);
        };
        let number = value
            .trim_end_matches(['f', 'F'])
            .parse::<f32>()
            .map_err(|e| format!("Config {key}: {e}"))?;
        if !number.is_finite() {
            return Err(format!("Non-finite {key}"));
        }
        Ok(number)
    }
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

    /// Load a user settings layer if it has been created for this project.
    pub fn optional(path: &Path) -> Result<Option<Self>, String> {
        match fs::read(path) {
            Ok(bytes) => Self::parse(&bytes)
                .map(Some)
                .map_err(|e| format!("Invalid {}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Read {}: {e}", path.display())),
        }
    }

    /// Read a native Boolean while keeping absent keys distinct from explicit false.
    pub fn get_bool(&self, section: &str, key: &str) -> Option<bool> {
        self.values(section, key).last().map(|v| {
            ["true", "yes", "on"]
                .iter()
                .any(|s| v.eq_ignore_ascii_case(s))
                || v.parse::<i64>().is_ok_and(|n| n != 0)
        })
    }

    /// Update a scalar Boolean or add its missing section without rewriting other entries.
    pub fn set_bool(&mut self, section: &str, key: &str, enabled: bool) -> Result<(), String> {
        self.set_string(section, key, if enabled { "True" } else { "False" })
            .map_err(|e| format!("Set Boolean: {e}"))
    }

    /// Update or insert a single-line native setting without reformatting adjacent sections.
    pub fn set_string(&mut self, section: &str, key: &str, value: &str) -> Result<(), String> {
        if value.contains(['\r', '\n', '\0']) {
            return Err("Expected one settings line".into());
        }
        if section.trim().is_empty()
            || key.trim().is_empty()
            || section.contains(['[', ']', '\r', '\n', '\0'])
            || key.contains(['=', '\r', '\n', '\0'])
            || key.starts_with(['+', '-', '.', '!', '^', ';', '['])
        {
            return Err("Invalid scalar section or key".into());
        }
        let eol = if self.text.contains('\n') && !self.text.contains("\r\n") {
            "\n"
        } else {
            "\r\n"
        };
        let mut insertion = None;
        let mut active = false;
        let mut offset = 0;
        for raw in self.text.split_inclusive('\n') {
            let line = raw.trim_start_matches('\u{feff}').trim();
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                active = name == section;
            } else if active
                && let Some((field, _)) = line.split_once('=')
                && field.trim_end().eq_ignore_ascii_case(key)
            {
                return self
                    .replace_scalar(section, key, value)
                    .map_err(|e| format!("Update setting: {e}"));
            }
            offset += raw.len();
            if active {
                insertion = Some(offset);
            }
        }
        let at = insertion.unwrap_or(self.text.len());
        let mut entry = String::new();
        if at > 0 && !self.text[..at].ends_with(['\n', '\u{feff}']) {
            entry.push_str(eol);
        }
        if insertion.is_none() {
            entry.push_str(&format!("[{section}]{eol}"));
        }
        entry.push_str(&format!("{key}={value}{eol}"));
        self.text.insert_str(at, &entry);
        Ok(())
    }

    /// Move an existing additive value to the end of its section without duplicating it.
    pub fn promote_array_entry(
        &mut self,
        section: &str,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        let mut active = false;
        let mut offset = 0;
        let mut previous = None;
        for raw in self.text.split_inclusive('\n') {
            let line = raw.trim_start_matches('\u{feff}').trim();
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                active = name.eq_ignore_ascii_case(section);
            } else if active
                && let Some((field, entry)) = line.strip_prefix('+').and_then(|s| s.split_once('='))
                && field.trim().eq_ignore_ascii_case(key)
                && entry.trim() == value
            {
                previous = Some(offset..offset + raw.len());
            }
            offset += raw.len();
        }
        if let Some(range) = previous {
            self.text.replace_range(range, "");
        }
        self.update_array_entry(section, key, None, value)
            .map_err(|e| format!("Promote {section}.{key}: {e}"))
    }

    /// Replace one serialized array member or append a unique addition without rewriting siblings.
    pub fn update_array_entry(
        &mut self,
        section: &str,
        key: &str,
        original: Option<&str>,
        value: &str,
    ) -> Result<(), String> {
        if value.contains(['\r', '\n', '\0'])
            || key.is_empty()
            || key.contains(['=', '\r', '\n', '\0'])
        {
            return Err("Invalid array entry".into());
        }
        let mut offset = 0;
        let mut active = false;
        let mut insert = None;
        let mut target = None;
        for raw in self.text.split_inclusive('\n') {
            let line = raw.trim_start_matches('\u{feff}').trim();
            if let Some(name) = line.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                active = name == section;
            } else if active
                && let Some((field, old)) = line.split_once('=')
                && field
                    .trim_end()
                    .trim_start_matches(['+', '.'])
                    .eq_ignore_ascii_case(key)
                && original == Some(old.trim())
            {
                let start = offset + raw.find('=').ok_or("Missing array delimiter")? + 1;
                target = Some(start..offset + raw.trim_end_matches(['\r', '\n']).len());
            }
            offset += raw.len();
            if active {
                insert = Some(offset);
            }
        }
        if let Some(range) = target {
            self.text.replace_range(range, value);
        } else if original.is_some() {
            return Err(format!("Missing array member {section}.{key}"));
        } else {
            if section.trim().is_empty() || section.contains(['[', ']', '\r', '\n', '\0']) {
                return Err("Invalid array section".into());
            }
            let eol = if self.text.contains('\n') && !self.text.contains("\r\n") {
                "\n"
            } else {
                "\r\n"
            };
            let at = insert.unwrap_or(self.text.len());
            let mut line = String::new();
            if at > 0 && !self.text[..at].ends_with(['\n', '\u{feff}']) {
                line.push_str(eol);
            }
            if insert.is_none() {
                line.push_str(&format!("[{section}]{eol}"));
            }
            line.push_str(&format!("+{key}={value}{eol}"));
            self.text.insert_str(at, &line);
        }
        Ok(())
    }

    /// Publish a complete settings layer using a sibling file on the same volume.
    pub fn save_settings(&self, path: &Path) -> Result<(), String> {
        let dir = path.parent().ok_or("Missing settings directory")?;
        fs::create_dir_all(dir).map_err(|e| format!("Create {}: {e}", dir.display()))?;
        let tmp = path.with_extension(format!("ini.{}.tmp", std::process::id()));
        let mut file =
            fs::File::create_new(&tmp).map_err(|e| format!("Create {}: {e}", tmp.display()))?;
        let result = file
            .write_all(self.text.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = result.and_then(|_| fs::rename(&tmp, path)) {
            fs::remove_file(&tmp)
                .map_err(|cleanup| format!("Save {}: {e}, cleanup: {cleanup}", path.display()))?;
            return Err(format!("Save {}: {e}", path.display()));
        }
        Ok(())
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
        let mut result = Vec::new();
        self.collect_entries(section, key, repeated, &mut result);
        result
    }

    /// Apply one config layer to an inherited array, replacing it on the first plain assignment.
    pub fn apply_array<'a>(&'a self, section: &str, key: &str, result: &mut Vec<&'a str>) {
        self.collect_entries(section, key, true, result);
    }

    /// Process scalar and array operators against the values inherited so far.
    fn collect_entries<'a>(
        &'a self,
        section: &str,
        key: &str,
        repeated: bool,
        result: &mut Vec<&'a str>,
    ) {
        let mut active = false;
        let mut assigned = false;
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
                "" if repeated && !assigned => {
                    result.clear();
                    result.push(value);
                    assigned = true;
                }
                "" if !repeated && !result.is_empty() => {
                    let last = result.len() - 1;
                    result[last] = value;
                }
                _ => result.push(value),
            }
        }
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
