use serde_json::Value;
use std::{fs, io::Write, path::Path};

#[derive(Debug, PartialEq)]
pub struct FProjectDescriptor {
    fields: Value,
}

impl FProjectDescriptor {
    /// Read a project or plugin JSON object without discarding unrecognized fields.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let fields: Value =
            serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes))
                .map_err(|e| format!("Descriptor JSON failed: {e}"))?;
        if fields
            .get("FileVersion")
            .and_then(Value::as_u64)
            .is_none_or(|v| v == 0)
        {
            return Err("Missing or invalid descriptor FileVersion".into());
        }
        for table in ["Modules", "Plugins"] {
            if let Some(data) = fields.get(table)
                && !data.is_array()
            {
                return Err(format!("Invalid descriptor array {table}"));
            }
        }
        Ok(Self { fields })
    }

    /// Load a native descriptor from its original path.
    pub fn read(path: &Path) -> Result<Self, String> {
        let bytes =
            fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::parse(&bytes).map_err(|e| format!("Invalid descriptor {}: {e}", path.display()))
    }

    /// Access a field without assuming the project has a particular module layout.
    pub fn field(&self, name: &str) -> Option<&Value> {
        self.fields.get(name)
    }

    /// Resolve an editor plugin reference against its descriptor default on Win64.
    pub fn editor_plugin_enabled(&self, name: &str, enabled_by_default: bool) -> bool {
        let entry = self
            .field("Plugins")
            .and_then(Value::as_array)
            .and_then(|list| {
                list.iter().find(|p| {
                    p["Name"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
            });
        let Some(plugin) = entry else {
            return enabled_by_default
                && self.fields["DisableEnginePluginsByDefault"].as_bool() != Some(true);
        };
        let allows = |field: &str, deny: &str, target: &str| {
            let matches = |items: &Vec<Value>| {
                items.iter().any(|s| {
                    s.as_str()
                        .is_some_and(|value| value.eq_ignore_ascii_case(target))
                })
            };
            plugin[field]
                .as_array()
                .is_none_or(|items| items.is_empty() || matches(items))
                && !plugin[deny].as_array().is_some_and(matches)
        };
        plugin["Enabled"].as_bool() == Some(true)
            && allows("PlatformAllowList", "PlatformDenyList", "Win64")
            && allows("TargetAllowList", "TargetDenyList", "Editor")
    }

    /// Edit the standard descriptor description.
    pub fn set_description(&mut self, text: String) {
        self.fields["Description"] = Value::String(text);
    }

    /// Serialize the native descriptor object as formatted UTF-8.
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(&self.fields)
            .map_err(|e| format!("Failed to encode descriptor: {e}"))
    }

    /// Save to a new file and verify the reloaded descriptor field by field.
    pub fn save_as(&self, path: &Path) -> Result<(), String> {
        let bytes = self
            .encode()
            .map_err(|e| format!("Failed to serialize {}: {e}", path.display()))?;
        let mut f = fs::File::create_new(path)
            .map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|e| format!("Failed to save {}: {e}", path.display()))?;
        drop(f);
        let check = Self::read(path).map_err(|e| format!("Descriptor reload failed: {e}"))?;
        if *self != check {
            return Err(format!(
                "Descriptor mismatch after saving {}",
                path.display()
            ));
        }
        Ok(())
    }
}
