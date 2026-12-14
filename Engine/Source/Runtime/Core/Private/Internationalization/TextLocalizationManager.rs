use super::{FCulture, FText, FTextLocalizationResource};
use std::{fs, path::Path, sync::OnceLock};

static MANAGER: OnceLock<FTextLocalizationManager> = OnceLock::new();

pub struct FTextLocalizationManager {
    pub culture: FCulture,
    pub resources: Vec<FTextLocalizationResource>,
}

impl FTextLocalizationManager {
    /// Initialize one process-local language table before constructing the first widgets.
    pub fn initialize(editor: bool) -> Result<&'static Self, String> {
        if let Some(manager) = MANAGER.get() {
            return Ok(manager);
        }
        let culture = FCulture::system().map_err(|e| format!("Locale detection failed: {e}"))?;
        let mut manager = Self {
            culture,
            resources: Vec::new(),
        };
        if let Some(engine) = std::env::var_os("UE_ENGINE_DIR").filter(|s| !s.is_empty()) {
            let root = Path::new(&engine).join("Content/Localization");
            if editor {
                let config = Path::new(&engine).join("Config");
                let mut properties = true;
                for layer in ["BaseEngine.ini", "BaseEditorSettings.ini"] {
                    let settings = crate::config::FConfigFile::optional(&config.join(layer))
                        .map_err(|e| format!("Load localization settings from {layer}: {e}"))?;
                    if let Some(enabled) = settings.and_then(|ini| {
                        ini.get_bool("Internationalization", "ShouldUseLocalizedPropertyNames")
                    }) {
                        properties = enabled;
                    }
                }
                for target in ["Editor", "ToolTips", "Category", "PropertyNames"] {
                    if target != "PropertyNames" || properties {
                        manager
                            .load(&root, target)
                            .map_err(|e| format!("{target} localization failed: {e}"))?;
                    }
                }
            }
            manager
                .load(&root, "Engine")
                .map_err(|e| format!("Engine localization failed: {e}"))?;
        }
        Ok(MANAGER.get_or_init(|| manager))
    }

    /// Load the exact culture and then its language fallback, retaining mount priority.
    fn load(&mut self, root: &Path, target: &str) -> Result<(), String> {
        let locale = &self.culture.name;
        let language = locale.split_once('-').map(|(lang, _)| lang);
        for culture in std::iter::once(locale.as_str()).chain(language) {
            if culture == "en" {
                continue;
            }
            let path = root
                .join(target)
                .join(culture)
                .join(format!("{target}.locres"));
            let bytes = match fs::read(&path) {
                Ok(data) => data,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("Failed to read {}: {e}", path.display())),
            };
            let resource = FTextLocalizationResource::read(&bytes)
                .map_err(|e| format!("Failed to parse {}: {e}", path.display()))?;
            self.resources.push(resource);
        }
        Ok(())
    }

    /// Borrow loaded resources without triggering file access from text rendering.
    pub fn current() -> Option<&'static Self> {
        MANAGER.get()
    }

    /// Reject stale translations when a source string changes under the same key.
    pub fn display<'a>(&'a self, text: FText<'a>) -> &'a str {
        for resource in &self.resources {
            if let Some(value) = resource
                .namespaces
                .get(text.namespace)
                .and_then(|s| s.get(text.key))
                && value.source_hash == FText::source_hash(text.source)
            {
                return &value.translation;
            }
        }
        text.source
    }
}
