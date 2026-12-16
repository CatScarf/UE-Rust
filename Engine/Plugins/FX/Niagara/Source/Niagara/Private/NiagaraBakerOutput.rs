/// Base baker output metadata matching UE `UNiagaraBakerOutput`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraBakerOutput {
    pub output_name: String,
}

impl UNiagaraBakerOutput {
    /// Construct a baker output with sanitized default name (`PostInitProperties`).
    pub fn new(raw_name: &str) -> Self {
        Self {
            output_name: Self::sanitize_output_name(raw_name),
        }
    }

    /// Replace disallowed filename characters `' '`, `';'`, `':'`, `','` with `'_'` (`SanitizeOutputName`).
    pub fn sanitize_output_name(name: &str) -> String {
        name.chars()
            .map(|ch| match ch {
                ' ' | ';' | ':' | ',' => '_',
                other => other,
            })
            .collect()
    }

    /// Format asset package path replacing `{AssetFolder}`, `{AssetName}`, `{OutputName}`, `{FrameIndex}` (`GetAssetPath`).
    pub fn get_asset_path(
        &self,
        path_format: &str,
        system_asset_folder: &str,
        system_asset_name: &str,
        frame_index: i32,
    ) -> String {
        let frame_str = format!("{frame_index:03}");
        let out_name = Self::sanitize_output_name(&self.output_name);
        let formatted = path_format
            .replace("{AssetFolder}", system_asset_folder)
            .replace("{AssetName}", system_asset_name)
            .replace("{OutputName}", &out_name)
            .replace("{FrameIndex}", &frame_str);
        collapse_double_slashes(&formatted)
    }

    /// Return parent directory of formatted asset path (`GetAssetFolder`).
    pub fn get_asset_folder(
        &self,
        path_format: &str,
        system_asset_folder: &str,
        system_asset_name: &str,
        frame_index: i32,
    ) -> String {
        let path = self.get_asset_path(
            path_format,
            system_asset_folder,
            system_asset_name,
            frame_index,
        );
        parent_path(&path)
    }

    /// Format export disk path replacing `{SavedDir}`, `{ProjectDir}`, `{AssetName}`, `{OutputName}`, `{FrameIndex}` (`GetExportPath`).
    pub fn get_export_path(
        &self,
        path_format: &str,
        saved_dir: &str,
        project_dir: &str,
        system_asset_name: &str,
        frame_index: i32,
    ) -> String {
        let frame_str = format!("{frame_index:03}");
        let out_name = Self::sanitize_output_name(&self.output_name);
        let formatted = path_format
            .replace("{SavedDir}", saved_dir)
            .replace("{ProjectDir}", project_dir)
            .replace("{AssetName}", system_asset_name)
            .replace("{OutputName}", &out_name)
            .replace("{FrameIndex}", &frame_str);
        collapse_double_slashes(&formatted)
    }

    /// Return parent directory of formatted export path (`GetExportFolder`).
    pub fn get_export_folder(
        &self,
        path_format: &str,
        saved_dir: &str,
        project_dir: &str,
        system_asset_name: &str,
        frame_index: i32,
    ) -> String {
        let path = self.get_export_path(
            path_format,
            saved_dir,
            project_dir,
            system_asset_name,
            frame_index,
        );
        parent_path(&path)
    }
}

/// Collapse consecutive `"//"` segments matching `AssetPath.ReplaceInline(TEXT("//"), TEXT("/"))`.
fn collapse_double_slashes(input: &str) -> String {
    let mut s = input.to_string();
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    s
}

/// Return directory portion before the last `'/'`.
fn parent_path(path: &str) -> String {
    match path.rfind('/') {
        Some(idx) => path[..idx].to_string(),
        None => String::new(),
    }
}
