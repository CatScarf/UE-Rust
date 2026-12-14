use std::path::{Path, PathBuf};

pub struct FGlobalShader {
    pub source: &'static str,
    pub entry: &'static str,
    pub profile: &'static str,
}

impl FGlobalShader {
    /// Enumerate the fullscreen scene pass stages.
    pub fn scene() -> [Self; 5] {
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
            Self {
                source,
                entry: "TraceScreenProbesCS",
                profile: "cs_6_0",
            },
            Self {
                source,
                entry: "SpatialFilterCS",
                profile: "cs_6_0",
            },
            Self {
                source,
                entry: "MainCS",
                profile: "cs_6_0",
            },
        ]
    }

    /// Select the vertex-id triangle permutation from the mounted wide resolve pass.
    pub fn wide_resolve_vertex() -> Self {
        Self {
            source: "/Engine/Private/WideCustomResolveShaders.usf",
            entry: "WideCustomResolveVS",
            profile: "vs_6_0",
        }
    }

    /// Select the bounded structured uint permutation of the engine clear pass.
    pub fn clear_structured() -> Self {
        Self {
            source: "/Engine/Private/ClearReplacementShaders.usf",
            entry: "ClearCS",
            profile: "cs_6_0",
        }
    }

    /// Request the floating-point permutation of the upstream visibility clear.
    pub fn visibility_clear() -> Self {
        Self {
            source: "/Engine/Private/HairStrands/HairStrandsVisibilityClearPS.usf",
            entry: "ClearPS",
            profile: "ps_6_0",
        }
    }

    /// Resolve the configured external engine mount without changing the fallback shader tree.
    pub fn external_root() -> Option<PathBuf> {
        std::env::var_os("UE_SHADER_ROOT")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("UE_ENGINE_DIR").map(|v| PathBuf::from(v).join("Shaders")))
    }

    /// Isolate shader objects from authored HLSL.
    pub fn output(&self, root: &Path) -> PathBuf {
        root.join("Intermediate/Shaders/D3D12")
            .join(format!("{}.dxil", self.entry))
    }
}
