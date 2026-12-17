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

    /// Project a subpixel billboard quad around its actor origin using camera distance scaling.
    pub fn project_quad(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, [f32; 4])> {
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
        let (depth, [cx, cy]) = view.project_subpixel(pivot)?;
        let radius = if view.parallel {
            view.focal
        } else {
            let zoom = 2. * view.focal / view.rect.width().max(view.rect.height()).max(1) as f32;
            view.focal / depth * (depth * 0.0025 / zoom).min(1.)
        } * self.scale
            * 0.25;
        let rx = radius * self.sprite.width as f32;
        let ry = radius * self.sprite.height as f32;
        if rx < 0.5 || ry < 0.5 {
            return None;
        }
        let bounds = [cx - rx, cy - ry, cx + rx, cy + ry];
        let visible = bounds[2] > view.rect.min.x as f32
            && bounds[0] < view.rect.max.x as f32
            && bounds[3] > view.rect.min.y as f32
            && bounds[1] < view.rect.max.y as f32;
        visible.then_some((depth, bounds))
    }

    /// Preserve the full UV domain across viewport edges and occluders.
    pub fn project_bounds(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, FIntRect)> {
        let (depth, [min_x, min_y, max_x, max_y]) = self.project_quad(view, world)?;
        let cx = ((min_x + max_x) * 0.5).round() as i32;
        let cy = ((min_y + max_y) * 0.5).round() as i32;
        let x = ((max_x - min_x) * 0.5).round() as i32;
        let y = ((max_y - min_y) * 0.5).round() as i32;
        if x < 1 || y < 1 {
            return None;
        }
        let rect = FIntRect::new(
            cx.saturating_sub(x),
            cy.saturating_sub(y),
            cx.saturating_add(x),
            cy.saturating_add(y),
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

    /// Return whether an editor sprite category is active in this view.
    fn is_category_visible(&self, view: &FSceneView, world: &UWorld) -> Option<()> {
        let flags = view.sprite_visibility?;
        let actor = world.partition.as_ref()?.actors.get(self.component.owner)?;
        if FSpriteCategory::for_component(&actor.class, false)
            .is_some_and(|category| !flags[category as usize])
        {
            return None;
        }
        Some(())
    }

    /// Filter editor categories before submitting subpixel world-space sprites.
    pub fn visible_quad(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, [f32; 4])> {
        self.is_category_visible(view, world)?;
        self.component.project_quad(view, world)
    }

    /// Filter editor categories before submitting world-space sprites.
    pub fn visible(&self, view: &FSceneView, world: &UWorld) -> Option<(f32, FIntRect)> {
        self.is_category_visible(view, world)?;
        self.component.project_bounds(view, world)
    }
}
