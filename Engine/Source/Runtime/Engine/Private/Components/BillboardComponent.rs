use crate::{FSceneView, UWorld};
use std::sync::Arc;
use ue_core::{FIntRect, thumbnail::FObjectThumbnail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FSpriteCategory {
    Fog,
    Lighting,
    Navigation,
    PlayerStart,
}

impl FSpriteCategory {
    pub const ALL: [Self; 4] = [
        Self::Fog,
        Self::Lighting,
        Self::Navigation,
        Self::PlayerStart,
    ];

    /// Resolve the sprite category assigned by each actor's editor component.
    pub fn for_component(class: &str, arrow: bool) -> Option<Self> {
        match class {
            "PlayerStart" if arrow => Some(Self::Navigation),
            "PlayerStart" => Some(Self::PlayerStart),
            "SkyLight" | "DirectionalLight" | "PointLight" | "SpotLight" => Some(Self::Lighting),
            "SkyAtmosphere" | "VolumetricCloud" | "ExponentialHeightFog" => Some(Self::Fog),
            _ => None,
        }
    }

    /// Resolve the engine localization key for the registered category.
    pub fn label(self) -> &'static str {
        let (key, name) = match self {
            Self::Fog => ("Fog", "Fog"),
            Self::Lighting => ("Lighting", "Lighting"),
            Self::Navigation => ("Navigation", "Navigation"),
            Self::PlayerStart => ("PlayerStart", "Player Start"),
        };
        ue_core::internationalization::FText::localized("SpriteCategory", key, name)
    }
}

pub struct UBillboardComponent {
    pub owner: usize,
    pub sprite: Arc<FObjectThumbnail>,
    pub scale: f32,
}

impl UBillboardComponent {
    /// Identify editor sprite resources and the default component scale for supported actor classes.
    pub fn resource(class: &str) -> Option<(&'static str, f32)> {
        match class {
            "PointLight" => Some(("/Engine/EditorResources/LightIcons/S_LightPoint", 0.5)),
            "SpotLight" => Some(("/Engine/EditorResources/LightIcons/S_LightSpot", 0.5)),
            "SkyLight" => Some(("/Engine/EditorResources/LightIcons/SkyLight", 1.)),
            "DirectionalLight" => {
                Some(("/Engine/EditorResources/LightIcons/S_LightDirectional", 0.5))
            }
            "SkyAtmosphere" => Some(("/Engine/EditorResources/S_SkyAtmosphere", 0.5)),
            "VolumetricCloud" => Some(("/Engine/EditorResources/S_VolumetricCloud", 0.5)),
            "ExponentialHeightFog" => Some(("/Engine/EditorResources/S_ExpoHeightFog", 0.5)),
            "PlayerStart" => Some(("/Engine/EditorResources/S_Player", 0.5)),
            _ => None,
        }
    }

    /// Query visibility at the center for single-point callers.
    pub fn project(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, FIntRect)> {
        let (depth, rect) = self.project_bounds(view, world)?;
        let center = ue_core::FIntPoint {
            x: rect.min.x + rect.width() / 2,
            y: rect.min.y + rect.height() / 2,
        };
        self.visible_at(view, world, center, depth)
            .then_some((depth, rect))
    }

    /// Test forward depth along the picking ray through the current pointer.
    pub fn visible_at(
        &self,
        view: &FSceneView,
        world: &UWorld,
        point: ue_core::FIntPoint,
        depth: f32,
    ) -> bool {
        view.rect.contains(point) && view.trace(world, point).is_none_or(|(_, z)| z >= depth)
    }

    /// Preserve the full UV domain across viewport edges and occluders.
    pub fn project_bounds(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, FIntRect)> {
        if view.hidden(world, self.owner) {
            return None;
        }
        let pivot = world
            .partition
            .as_ref()?
            .transforms
            .get(self.owner)?
            .translation
            .map(|x| x as f32);
        let center = view.project(pivot)?;
        let depth = (0..3)
            .map(|i| (pivot[i] - view.origin[i]) * view.forward[i])
            .sum::<f32>();
        let radius = if view.parallel {
            view.focal
        } else {
            let zoom = 2. * view.focal / view.rect.width().max(view.rect.height()).max(1) as f32;
            view.focal / depth * (depth * 0.0025 / zoom).min(1.)
        } * self.scale
            * 0.25;
        let x = (radius * self.sprite.width as f32).round() as i32;
        let y = (radius * self.sprite.height as f32).round() as i32;
        if x < 1 || y < 1 {
            return None;
        }
        let rect = FIntRect::new(
            center.x.saturating_sub(x),
            center.y.saturating_sub(y),
            center.x.saturating_add(x),
            center.y.saturating_add(y),
        );
        let mut clipped = rect;
        clipped.clip(view.rect);
        (clipped.width() > 0 && clipped.height() > 0).then_some((depth, rect))
    }
}

pub type FSpriteTexture = (Arc<FObjectThumbnail>, Arc<Vec<[f32; 4]>>);

pub struct FSpriteSceneProxy {
    pub component: UBillboardComponent,
    pub mips: Arc<Vec<[f32; 4]>>,
}

impl FSpriteSceneProxy {
    /// Share the decoded editor texture and mip chain across actor instances.
    pub fn texture(bytes: &[u8]) -> Result<FSpriteTexture, String> {
        let source = crate::materials::texture::UTexture2D::build_source(bytes, false)
            .map_err(|e| format!("Read billboard source: {e}"))?;
        let image = image_wrapper::FImage::decode(&source.image)
            .map_err(|e| format!("Decode billboard pixels: {e}"))?;
        let mut program = crate::material_compiler::FMaterialProgram::default();
        program
            .append_texture_levels(
                image.width,
                image.height,
                &image.pixels,
                source.srgb,
                source.generate_mips,
            )
            .map_err(|e| format!("Build billboard mips: {e}"))?;
        Ok((Arc::new(source.image), program.textures))
    }

    /// Filter editor categories before submitting world-space sprites.
    pub fn visible(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, FIntRect)> {
        let flags = view.sprite_visibility?;
        let actor = world.partition.as_ref()?.actors.get(self.component.owner)?;
        if FSpriteCategory::for_component(&actor.class, false)
            .is_some_and(|category| !flags[category as usize])
        {
            return None;
        }
        self.component.project_bounds(view, world)
    }
}
