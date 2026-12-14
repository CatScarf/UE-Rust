use std::path::PathBuf;
use ue_core::config::FConfigFile;

pub struct FMaterialDefaultPaths;

impl FMaterialDefaultPaths {
    /// Prefer the RenderAssets section per key, including explicitly empty values.
    pub fn surface<'a>(
        base: Option<&'a FConfigFile>,
        project: Option<&'a FConfigFile>,
    ) -> Option<&'a str> {
        for section in [
            "/Script/RenderAssets.MaterialInterface",
            "/Script/Engine.Engine",
        ] {
            for layer in [project, base].into_iter().flatten() {
                if let Some(&object) = layer.values(section, "DefaultMaterialName").last() {
                    let path = object
                        .split_once('.')
                        .map_or(object, |(package, _)| package);
                    return (!path.is_empty()).then_some(path);
                }
            }
        }
        None
    }

    /// Resolve the mounted engine and project surface material without loading the graph.
    pub fn load(project: Option<&FConfigFile>) -> Result<Option<String>, String> {
        let root = std::env::var_os("UE_ENGINE_DIR").filter(|v| !v.is_empty());
        let base = if let Some(root) = root {
            FConfigFile::optional(&PathBuf::from(root).join("Config/BaseEngine.ini"))
                .map_err(|e| format!("Read engine material defaults: {e}"))?
        } else {
            None
        };
        Ok(Self::surface(base.as_ref(), project).map(str::to_owned))
    }
}
