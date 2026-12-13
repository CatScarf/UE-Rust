use std::path::{Path, PathBuf};

pub struct FGlobalShader {
    pub source: &'static str,
    pub entry: &'static str,
    pub profile: &'static str,
}

impl FGlobalShader {
    /// Enumerate the fullscreen scene pass stages.
    pub fn scene() -> [Self; 2] {
        let source = "/Engine/Private/RayTracing/RayTracingDebug.usf";
        [
            Self {
                source,
                entry: "MainVS",
                profile: "vs_6_0",
            },
            Self {
                source,
                entry: "MainPS",
                profile: "ps_6_0",
            },
        ]
    }

    /// Isolate shader objects from authored HLSL.
    pub fn output(&self, root: &Path) -> PathBuf {
        root.join("Intermediate/Shaders/D3D12")
            .join(format!("{}.dxil", self.entry))
    }
}
