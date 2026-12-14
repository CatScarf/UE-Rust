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

    /// Project a camera-facing sprite and reject pivots hidden behind the nearest visible surface.
    pub fn project(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, FIntRect)> {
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
        if !view.rect.contains(center) {
            return None;
        }
        let depth = (0..3)
            .map(|i| (pivot[i] - view.origin[i]) * view.forward[i])
            .sum::<f32>();
        if view
            .trace(world, center)
            .is_some_and(|(_, d)| d + 0.01 < depth)
        {
            return None;
        }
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
        Some((
            depth,
            FIntRect::new(center.x - x, center.y - y, center.x + x, center.y + y),
        ))
    }
}
