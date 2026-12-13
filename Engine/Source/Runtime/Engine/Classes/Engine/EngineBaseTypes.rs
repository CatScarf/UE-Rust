use ue_core::internationalization::FText;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(i32)]
pub enum EViewModeIndex {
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
            Self::Unlit => FText::localized("UViewModeUtils", "UViewModeUtils_VMI_Unlit", "Unlit"),
            Self::LightingOnly => FText::localized(
                "UViewModeUtils",
                "UViewModeUtils_VMI_LightingOnly",
                "Lighting Only",
            ),
            Self::VisualizeBuffer => "World Normal",
        }
    }
}
