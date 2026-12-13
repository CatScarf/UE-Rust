use super::global::FGlobalShader;
use std::{fs, path::Path};

pub struct FShaderMap {
    pub vertex: Vec<u8>,
    pub pixel: Vec<u8>,
}

impl FShaderMap {
    /// Load the matching DXIL vertex and pixel objects.
    pub fn load(root: &Path) -> Result<Self, String> {
        let [vs, ps] = FGlobalShader::scene();
        let load = |s: FGlobalShader| {
            let path = s.output(root);
            let bytes =
                fs::read(&path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
            if !bytes.starts_with(b"DXBC") {
                return Err(format!("Invalid DXIL container {}", path.display()));
            }
            Ok(bytes)
        };
        Ok(Self {
            vertex: load(vs).map_err(|e| format!("Vertex shader failed: {e}"))?,
            pixel: load(ps).map_err(|e| format!("Pixel shader failed: {e}"))?,
        })
    }
}
