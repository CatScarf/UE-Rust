#[path = "ShaderMinifier.rs"]
pub mod minifier;

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Map an engine shader virtual path into the project shader tree.
pub fn resolve(root: &Path, virtual_path: &str) -> Result<PathBuf, String> {
    mounted(&root.join("Engine/Shaders"), virtual_path)
}

/// Restrict UE virtual shader names to files beneath a single logical mount.
pub fn mounted(root: &Path, virtual_path: &str) -> Result<PathBuf, String> {
    let relative = virtual_path
        .strip_prefix("/Engine/")
        .ok_or_else(|| format!("Unknown shader root {virtual_path}"))?;
    if relative.split('/').any(|p| {
        p.is_empty()
            || p == ".."
            || p == "."
            || p.ends_with([' ', '.'])
            || p.chars().any(char::is_control)
            || p.contains(['\\', ':'])
    }) {
        return Err(format!("Invalid shader path {virtual_path}"));
    }
    Ok(root.join(relative))
}

#[derive(Clone, Default)]
pub struct FShaderCompilerInput(blake3::Hasher);

impl FShaderCompilerInput {
    /// Frame each input to distinguish adjacent argument and file boundaries.
    pub fn append(&mut self, data: &[u8]) {
        self.0
            .update(&(data.len() as u64).to_le_bytes())
            .update(data);
    }

    /// Include both the dependency identity and its content in the permutation.
    pub fn file(&mut self, path: &Path) -> Result<(), String> {
        let bytes = fs::read(path)
            .map_err(|e| format!("Failed to read shader input {}: {e}", path.display()))?;
        self.append(path.as_os_str().as_encoded_bytes());
        self.append(&bytes);
        Ok(())
    }

    /// Bind cached bytecode to its exact input permutation.
    pub fn signature(&self, bytecode: &[u8]) -> [u8; 32] {
        let mut hash = self.clone();
        hash.append(bytecode);
        *hash.0.finalize().as_bytes()
    }

    /// Rebuild missing, stale or damaged shader objects.
    pub fn matches(&self, output: &Path) -> Result<bool, String> {
        let key = output.with_extension("blake3");
        if !output.is_file() || !key.is_file() {
            return Ok(false);
        }
        let saved = fs::read(&key).map_err(|e| format!("Failed to read {}: {e}", key.display()))?;
        let code =
            fs::read(output).map_err(|e| format!("Failed to read {}: {e}", output.display()))?;
        Ok(!code.is_empty() && saved == self.signature(&code))
    }

    /// Publish a cache signature only after a successful compiler invocation.
    pub fn save(&self, output: &Path) -> Result<(), String> {
        let code = fs::read(output)
            .map_err(|e| format!("Failed to read DXIL {}: {e}", output.display()))?;
        if code.is_empty() {
            return Err(format!("Empty shader object {}", output.display()));
        }
        fs::write(output.with_extension("blake3"), self.signature(&code))
            .map_err(|e| format!("Failed to sign {}: {e}", output.display()))
    }
}
