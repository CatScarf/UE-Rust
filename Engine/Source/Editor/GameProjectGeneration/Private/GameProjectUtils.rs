use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct GameProjectUtils;

impl GameProjectUtils {
    /// Reject reserved Windows device names and anything that could escape the chosen directory.
    pub fn validate_name(name: &str) -> Result<(), String> {
        let mut chars = name.chars();
        if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err("Start with a letter and use only letters, digits and underscores.".into());
        }
        let key = name.to_ascii_uppercase();
        if matches!(key.as_str(), "CON" | "NUL" | "PRN" | "AUX")
            || (key.starts_with("COM") || key.starts_with("LPT"))
                && key.len() == 4
                && key.as_bytes()[3].is_ascii_digit()
        {
            return Err(format!("{name} is reserved by Windows"));
        }
        Ok(())
    }

    /// Write a new text file without replacing any existing file.
    fn write(path: &Path, body: &str) -> Result<(), String> {
        let mut file =
            fs::File::create_new(path).map_err(|e| format!("Create {}: {e}", path.display()))?;
        if let Err(e) = file
            .write_all(body.as_bytes())
            .and_then(|_| file.sync_all())
        {
            drop(file);
            fs::remove_file(path).map_err(|cleanup| {
                format!(
                    "Write {}: {e}. Remove partial file: {cleanup}",
                    path.display()
                )
            })?;
            return Err(format!("Write {}: {e}", path.display()));
        }
        Ok(())
    }

    /// Create an empty content-only project with native configuration and publish its descriptor last.
    pub fn create_project(parent: &Path, name: &str) -> Result<PathBuf, String> {
        Self::validate_name(name).map_err(|e| format!("Project name: {e}"))?;
        if !parent.is_absolute() || !parent.is_dir() {
            return Err("Choose an existing absolute project directory.".into());
        }
        let folder = parent.join(name);
        fs::create_dir(&folder).map_err(|e| format!("Create {}: {e}", folder.display()))?;
        let config = folder.join("Config");
        let content = folder.join("Content");
        let game = config.join("DefaultGame.ini");
        let project = folder.join(format!("{name}.uproject"));
        let mut created = Vec::new();
        let result = (|| -> Result<(), String> {
            for dir in [&config, &content] {
                fs::create_dir(dir).map_err(|e| format!("Create {}: {e}", dir.display()))?;
                created.push(dir);
            }
            Self::write(
                &game,
                &format!(
                    "[/Script/EngineSettings.GeneralProjectSettings]\r\nProjectName={name}\r\n"
                ),
            )
            .map_err(|e| format!("Create project settings: {e}"))?;
            if let Err(e) = Self::write(
                &project,
                "{\n    \"FileVersion\": 3,\n    \"EngineAssociation\": \"\",\n    \"Category\": \"\",\n    \"Description\": \"\"\n}\n",
            ) {
                fs::remove_file(&game)
                    .map_err(|cleanup| format!("Descriptor: {e}. Remove settings: {cleanup}"))?;
                return Err(format!("Descriptor: {e}"));
            }
            Ok(())
        })();
        if let Err(e) = result {
            for dir in created.into_iter().rev().chain([&folder]) {
                fs::remove_dir(dir).map_err(|cleanup| {
                    format!("Create project: {e}. Remove {}: {cleanup}", dir.display())
                })?;
            }
            return Err(format!("Create {name}: {e}"));
        }
        Ok(project)
    }
}
