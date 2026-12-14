use std::path::{Path, PathBuf};
use ue_core::config::FConfigFile;

const HOME: &str = "/Script/MainFrame.HomeScreenSettings";
const EDITOR: &str = "/Script/UnrealEd.EditorSettings";
const RECENT: &str = "RecentlyOpenedProjectFiles";

impl super::SHomeScreen {
    /// Keep global preferences in the Rust engine's saved directory.
    pub fn settings_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../Saved/Config/WindowsEditor/EditorSettings.ini")
    }

    /// Read the startup preference without touching mounted reference engine settings.
    pub fn startup() -> Result<(bool, Option<PathBuf>), String> {
        let Some(config) = FConfigFile::optional(&Self::settings_path())
            .map_err(|e| format!("Read startup configuration: {e}"))?
        else {
            return Ok((false, None));
        };
        match Self::auto_load(&config) {
            None => return Ok((false, None)),
            Some(false) => return Ok((true, None)),
            Some(true) => {}
        }
        let mut entries = Vec::new();
        config.apply_array(EDITOR, RECENT, &mut entries);
        let recent = entries
            .into_iter()
            .rev()
            .filter_map(Self::project_path)
            .find(|p| p.is_file());
        Ok((recent.is_none(), recent))
    }

    /// Decode a project history entry while retaining native project paths.
    pub(super) fn project_path(entry: &str) -> Option<PathBuf> {
        let (_, tail) = entry.split_once("ProjectName=\"")?;
        let (name, _) = tail.split_once('"')?;
        let path = PathBuf::from(name.replace("\\\\", "\\"));
        (path.is_absolute()
            && !name.starts_with(['/', '\\'])
            && path
                .extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("uproject")))
        .then_some(path)
    }

    /// Resolve the home screen enum before its legacy editor setting.
    pub(super) fn auto_load(config: &FConfigFile) -> Option<bool> {
        config
            .values(HOME, "LoadAtStartup")
            .last()
            .and_then(|value| match *value {
                "HomeScreen" => Some(false),
                "LastProject" => Some(true),
                _ => None,
            })
            .or_else(|| config.get_bool(EDITOR, "bLoadTheMostRecentlyLoadedProjectAtStartup"))
    }

    /// Save both forms of the setting for editor versions that read the legacy flag.
    pub(super) fn set_startup(&mut self, last: bool) -> Result<(), String> {
        let path = Self::settings_path();
        let mut config = FConfigFile::optional(&path)
            .map_err(|e| format!("Open home preferences: {e}"))?
            .unwrap_or_default();
        config
            .set_bool(EDITOR, "bLoadTheMostRecentlyLoadedProjectAtStartup", last)
            .map_err(|e| format!("Set recent project flag: {e}"))?;
        config
            .set_string(
                HOME,
                "LoadAtStartup",
                if last { "LastProject" } else { "HomeScreen" },
            )
            .map_err(|e| format!("Set home startup option: {e}"))?;
        if let Some(current) = self.projects.first() {
            Self::record(&mut config, current)
                .map_err(|e| format!("Remember startup project: {e}"))?;
        }
        config
            .save_settings(&path)
            .map_err(|e| format!("Store home preferences: {e}"))?;
        self.last_project = last;
        Ok(())
    }

    /// Keep project history in native array order, newest last.
    fn record(config: &mut FConfigFile, current: &Path) -> Result<(), String> {
        let name = current.to_string_lossy().replace('\\', "/");
        if name.contains(['"', '\r', '\n']) {
            return Err("Invalid project history path".into());
        }
        let mut entries = Vec::new();
        config.apply_array(EDITOR, RECENT, &mut entries);
        let entry = format!("(ProjectName=\"{name}\")");
        if entries.last().is_some_and(|v| *v == entry) {
            return Ok(());
        }
        config
            .promote_array_entry(EDITOR, RECENT, &entry)
            .map_err(|e| format!("Append project history: {e}"))
    }

    /// Remember a successfully opened project only when the user selected recent-project startup.
    pub fn remember(&self, path: &Path) -> Result<(), String> {
        if !self.last_project {
            return Ok(());
        }
        let settings = Self::settings_path();
        let mut config = FConfigFile::optional(&settings)
            .map_err(|e| format!("Read project history: {e}"))?
            .unwrap_or_default();
        Self::record(&mut config, path).map_err(|e| format!("Add project history: {e}"))?;
        config
            .save_settings(&settings)
            .map_err(|e| format!("Save project history: {e}"))
    }
}
