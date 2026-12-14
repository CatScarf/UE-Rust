use super::widget::FWidgetProperties;
use core_uobject::package::FPackage;
use std::{path::Path, sync::Arc};
use ue_core::{paths::FPaths, thumbnail::FObjectThumbnail};
use ue_engine::{material_input::FMaterialGraph, materials::texture::UTexture2D};

pub(super) struct UImage {
    pub brush: Arc<FObjectThumbnail>,
    pub desired: [f32; 2],
}

impl UImage {
    /// Resolve native texture and material imports directly from the serialized brush.
    pub fn read(
        content: &Path,
        package: &FPackage,
        fields: &FWidgetProperties<'_>,
    ) -> Result<Self, String> {
        let brush = fields
            .nested("Brush")
            .map_err(|e| format!("Image brush: {e}"))?;
        let resource = brush
            .int("ResourceObject", 0)
            .map_err(|e| format!("Image source: {e}"))?;
        let entry = resource
            .checked_neg()
            .and_then(|v| usize::try_from(v).ok())
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| package.imports.get(i))
            .ok_or_else(|| format!("Expected imported brush {resource}"))?;
        let path = package
            .imported_package(resource)
            .map_err(|e| format!("Brush import {resource}: {e}"))?
            .ok_or("Missing image package")?;
        let file =
            FPaths::game_asset(content, path).map_err(|e| format!("Brush path {path}: {e}"))?;
        let source = match entry.class_name.as_str() {
            "Texture2D" => {
                let bytes =
                    std::fs::read(&file).map_err(|e| format!("Open {}: {e}", file.display()))?;
                UTexture2D::source_with_gamma(&bytes)
                    .map_err(|e| format!("Brush texture {path}: {e}"))?
                    .0
            }
            "Material" | "MaterialInstanceConstant" => {
                FMaterialGraph::ui_brush(&file, path, |key| {
                    FPaths::game_asset(content, key)
                        .map(Some)
                        .map_err(|e| format!("UI material dependency {key}: {e}"))
                })
                .map_err(|e| format!("Brush {path}: {e}"))?
            }
            class => return Err(format!("Unsupported brush class {class}")),
        };
        let desired = brush
            .vector("ImageSize", [32.; 2])
            .map_err(|e| format!("Brush size: {e}"))?;
        Ok(Self {
            brush: Arc::new(source),
            desired,
        })
    }
}
