use std::path::{Component, Path};

pub struct FPackageName;

impl FPackageName {
    /// Convert a loose package filename relative to its registered content mount.
    pub fn from_mount(root: &str, content: &Path, file: &Path) -> Result<String, String> {
        if root.is_empty() || root.contains(['/', '\\', '.', ':']) {
            return Err(format!("Invalid mount point {root}"));
        }
        let relative = file
            .strip_prefix(content)
            .map_err(|e| format!("{} outside {}: {e}", file.display(), content.display()))?;
        if !relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
            || relative.file_stem().is_none()
        {
            return Err(format!("Invalid mounted package {}", relative.display()));
        }
        let base = relative.with_extension("");
        let name = base
            .to_str()
            .ok_or_else(|| format!("Invalid package name {}", file.display()))?;
        Ok(format!("/{root}/{}", name.replace('\\', "/")))
    }

    /// Identify an unnamed legacy package by its resolved path and matching top-level export.
    pub fn legacy_asset(
        file: &Path,
        export: &str,
        requested: Option<&str>,
    ) -> Result<String, String> {
        let name = if let Some(path) = requested {
            path.to_owned()
        } else {
            let content = file
                .ancestors()
                .skip(1)
                .find(|p| {
                    p.file_name()
                        .is_some_and(|s| s.eq_ignore_ascii_case("Content"))
                })
                .ok_or_else(|| format!("Missing Content mount for {}", file.display()))?;
            let engine = content.parent().is_some_and(|p| {
                p.file_name()
                    .is_some_and(|v| v.eq_ignore_ascii_case("Engine"))
                    || std::env::var_os("UE_ENGINE_DIR").is_some_and(|dir| Path::new(&dir) == p)
            });
            Self::from_mount(if engine { "Engine" } else { "Game" }, content, file)
                .map_err(|e| format!("Legacy content path: {e}"))?
        };
        if !name
            .rsplit('/')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case(export))
            || !file
                .file_stem()
                .is_some_and(|s| s.eq_ignore_ascii_case(export))
        {
            return Err(format!(
                "Asset {export} does not identify {name} in {}",
                file.display()
            ));
        }
        Ok(name)
    }
}
