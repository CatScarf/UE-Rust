use ue_core::internationalization::FText;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum ESceneTextureId {
    BaseColor = 5,
    Specular = 6,
    Metallic = 7,
    #[default]
    WorldNormal = 8,
    Roughness = 11,
    MaterialAO = 12,
}

impl ESceneTextureId {
    pub const CHANNELS: [Self; 6] = [
        Self::BaseColor,
        Self::Metallic,
        Self::Specular,
        Self::Roughness,
        Self::WorldNormal,
        Self::MaterialAO,
    ];

    /// Resolve the display name registered by the engine buffer visualization materials.
    pub fn caption(self) -> &'static str {
        let (key, label) = match self {
            Self::BaseColor => ("BaseColorMat", "Base Color"),
            Self::Specular => ("BaseSpecularMat", "Specular"),
            Self::Metallic => ("BaseMetallicMat", "Metallic"),
            Self::Roughness => ("BaseRoughnessMat", "Roughness"),
            Self::WorldNormal => ("BaseWorldNormalMat", "World Normal"),
            Self::MaterialAO => ("BaseMaterialAOMat", "Material Ambient Occlusion"),
        };
        FText::localized("Engine.BufferVisualizationMaterials", key, label)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(i32)]
pub enum EViewModeIndex {
    BrushWireframe = 0,
    Unlit = 2,
    #[default]
    Lit = 3,
    LightingOnly = 5,
    VisualizeBuffer = 12,
}

impl EViewModeIndex {
    /// Label the supported viewport modes and the active buffer visualization.
    pub fn caption(self) -> &'static str {
        match self {
            Self::Lit => FText::localized("UViewModeUtils", "UViewModeUtils_VMI_Lit", "Lit"),
            Self::BrushWireframe => FText::localized(
                "UViewModeUtils",
                "UViewModeUtils_VMI_BrushWireframe",
                "Brush Wireframe",
            ),
            Self::Unlit => FText::localized("UViewModeUtils", "UViewModeUtils_VMI_Unlit", "Unlit"),
            Self::LightingOnly => FText::localized(
                "UViewModeUtils",
                "UViewModeUtils_VMI_LightingOnly",
                "Lighting Only",
            ),
            Self::VisualizeBuffer => FText::localized(
                "LevelEditorViewportToolbar",
                "VisualizeBufferViewModeDisplayName",
                "Buffer Visualization",
            ),
        }
    }
}
