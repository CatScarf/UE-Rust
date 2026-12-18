use crate::{
    instanced_static_mesh::FLevelMeshComponent, level::ULevel, local_light::ULocalLightComponent,
};
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use std::collections::{BTreeMap, BTreeSet};
use ue_core::transform::FTransform;

pub(crate) struct FLightAttachment {
    pub owner: usize,
    pub root: i32,
    pub actor: FTransform,
}

#[derive(Default)]
pub(crate) struct FComponentArchetypes {
    classes: BTreeMap<String, Result<FComponentClass, String>>,
}

#[derive(Clone, Default)]
pub(crate) struct FPaperDefaults {
    pub source_sprite: Option<String>,
    pub source_flipbook: Option<String>,
    pub sprite_color: Option<[f32; 4]>,
    pub overrides: Option<Vec<Option<String>>>,
}

impl FPaperDefaults {
    /// Extract optional Paper2D sprite or flipbook archetype defaults from component tags.
    fn from_tags(
        bytes: &[u8],
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let sprite = paper2d::UPaperSpriteComponent::read_tags(package, tags)?;
        let flipbook = paper2d::UPaperFlipbookComponent::read_tags(package, tags)?;
        let sprite_color = tags
            .iter()
            .any(|t| t.name == "SpriteColor")
            .then_some(sprite.sprite_color);
        let overrides = if tags.iter().any(|t| t.name == "OverrideMaterials") {
            Some(
                crate::component::UStaticMeshComponent::overrides(bytes, package, tags)
                    .map_err(|e| format!("Paper override materials: {e}"))?,
            )
        } else {
            None
        };
        Ok(Self {
            source_sprite: sprite.source_sprite,
            source_flipbook: flipbook.source_flipbook,
            sprite_color,
            overrides,
        })
    }

    /// Fill only unmodified Paper2D template defaults from a parent Blueprint class.
    fn inherit(&mut self, base: &Self) {
        self.source_sprite = self
            .source_sprite
            .take()
            .or_else(|| base.source_sprite.clone());
        self.source_flipbook = self
            .source_flipbook
            .take()
            .or_else(|| base.source_flipbook.clone());
        self.sprite_color = self.sprite_color.or(base.sprite_color);
        if self.overrides.is_none() {
            self.overrides = base.overrides.clone();
        }
    }
}

#[derive(Default)]
struct FComponentClass {
    components: BTreeMap<String, FLightTemplate>,
    transforms: BTreeMap<String, FTemplatePose>,
    paper: BTreeMap<String, FPaperDefaults>,
    parent: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) struct FTemplatePose {
    pose: FTransform,
    absolute: [bool; 3],
    present: [bool; 6],
    pub(crate) arrow: crate::arrow::FArrowDefaults,
    pub(crate) visible: Option<bool>,
}

impl FTemplatePose {
    /// Preserve explicit defaults independently of absent transform fields.
    fn read(tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let (pose, absolute) =
            ULevel::transform(tags).map_err(|e| format!("Component pose: {e}"))?;
        let present = [
            "RelativeLocation",
            "RelativeRotation",
            "RelativeScale3D",
            "bAbsoluteLocation",
            "bAbsoluteRotation",
            "bAbsoluteScale",
        ]
        .map(|key| tags.iter().any(|t| t.name == key));
        Ok(Self {
            pose,
            absolute,
            present,
            arrow: Default::default(),
            visible: tags
                .iter()
                .find(|t| t.name == "bVisible")
                .map(|t| t.flags & 16 != 0),
        })
    }

    /// Fill only properties absent from the more-derived component.
    fn inherit(&mut self, base: &Self) {
        self.arrow.inherit(base.arrow);
        self.visible = self.visible.or(base.visible);
        if !self.present[0] {
            self.pose.translation = base.pose.translation
        }
        if !self.present[1] {
            self.pose.rotation = base.pose.rotation
        }
        if !self.present[2] {
            self.pose.scale = base.pose.scale
        }
        for i in 0..3 {
            if !self.present[3 + i] {
                self.absolute[i] = base.absolute[i]
            }
        }
        for (set, inherited) in self.present.iter_mut().zip(base.present) {
            *set |= inherited
        }
    }

    /// Merge placed component overrides after collecting the class hierarchy.
    pub(crate) fn resolve(
        tags: &[FPropertyTag<'_>],
        base: Option<&Self>,
    ) -> Result<(FTransform, [bool; 3]), String> {
        let mut local = Self::read(tags).map_err(|e| format!("Instance pose: {e}"))?;
        if let Some(base) = base {
            local.inherit(base)
        }
        Ok((local.pose, local.absolute))
    }
}

pub(crate) type FAttachmentPose<'a> = ((FTransform, [bool; 3]), &'a FTemplatePoses);
pub(crate) type FTemplatePoses = BTreeMap<String, FTemplatePose>;

struct FLightTemplate {
    defaults: ULocalLightComponent,
    pose: (FTransform, [bool; 3]),
    keys: BTreeSet<String>,
}

impl FLightTemplate {
    /// Retain the set of overridden properties separately from native default values.
    fn read(
        package: &FPackage,
        kind: &str,
        tags: &[FPropertyTag<'_>],
        owner: usize,
    ) -> Result<Self, String> {
        let defaults = ULocalLightComponent::from_package(package, owner, kind, tags)
            .map_err(|e| format!("Light properties: {e}"))?;
        let pose = ULevel::transform(tags).map_err(|e| format!("Light transform: {e}"))?;
        let keys = tags.iter().map(|tag| tag.name.clone()).collect();
        Ok(Self {
            defaults,
            pose,
            keys,
        })
    }

    /// Fill unmodified fields from the nearest matching component archetype.
    fn inherit(&mut self, parent: &Self) {
        let child = &mut self.defaults;
        let base = &parent.defaults;
        for key in parent.keys.difference(&self.keys) {
            match key.as_str() {
                "Intensity" => child.intensity = base.intensity,
                "IntensityUnits" => child.units = base.units,
                "bUseInverseSquaredFalloff" => child.inverse_squared = base.inverse_squared,
                "LightFalloffExponent" => child.falloff_exponent = base.falloff_exponent,
                "AttenuationRadius" => child.attenuation_radius = base.attenuation_radius,
                "SourceRadius" => child.source_radius = base.source_radius,
                "SourceLength" => child.source_length = base.source_length,
                "InnerConeAngle" | "OuterConeAngle" => {
                    if let (Some(to), Some(from)) = (&mut child.cone_angles, base.cone_angles) {
                        let index = usize::from(key == "OuterConeAngle");
                        to[index] = from[index];
                    }
                }
                "LightColor" => child.color = base.color,
                "Temperature" => child.temperature = base.temperature,
                "bUseTemperature" => child.use_temperature = base.use_temperature,
                "bVisible" => child.visible = base.visible,
                "bAffectsWorld" => child.affects_world = base.affects_world,
                "CastShadows" => child.cast_shadows = base.cast_shadows,
                "ShadowResolutionScale" => {
                    child.shadow_resolution_scale = base.shadow_resolution_scale
                }
                "ShadowBias" => child.shadow_bias = base.shadow_bias,
                "ShadowSlopeBias" => child.shadow_slope_bias = base.shadow_slope_bias,
                "ShadowSharpen" => child.shadow_sharpen = base.shadow_sharpen,
                "VolumetricScatteringIntensity" => {
                    child.volumetric_scattering_intensity = base.volumetric_scattering_intensity
                }
                "IndirectLightingIntensity" => {
                    child.indirect_lighting_intensity = base.indirect_lighting_intensity
                }
                "IESTexture" => child.ies_profile = base.ies_profile.clone(),
                "bUseIESBrightness" => child.use_ies_brightness = base.use_ies_brightness,
                "IESBrightnessScale" => child.ies_brightness_scale = base.ies_brightness_scale,
                "LightFunctionMaterial" => {
                    child.light_function_material = base.light_function_material.clone()
                }
                "LightFunctionScale" => child.light_function_scale = base.light_function_scale,
                "LightFunctionFadeDistance" => {
                    child.light_function_fade_distance = base.light_function_fade_distance
                }
                "DisabledBrightness" => {
                    child.light_function_disabled_brightness =
                        base.light_function_disabled_brightness
                }
                "SourceWidth"
                | "SourceHeight"
                | "BarnDoorAngle"
                | "BarnDoorLength"
                | "LightFunctionConeAngle"
                | "bLightRequiresDoubling"
                | "bLightRequiresBrokenEVMath" => {
                    if let (Some(to), Some(from)) = (&mut child.rect, base.rect) {
                        match key.as_str() {
                            "SourceWidth" => to.source_width = from.source_width,
                            "SourceHeight" => to.source_height = from.source_height,
                            "BarnDoorAngle" => to.barn_door_angle = from.barn_door_angle,
                            "BarnDoorLength" => to.barn_door_length = from.barn_door_length,
                            "LightFunctionConeAngle" => {
                                to.light_function_cone_angle = from.light_function_cone_angle
                            }
                            "bLightRequiresDoubling" => to.legacy_doubling = from.legacy_doubling,
                            _ => to.broken_ev_math = from.broken_ev_math,
                        }
                    }
                }
                "Mobility" => child.movable = base.movable,
                "RelativeLocation" => self.pose.0.translation = parent.pose.0.translation,
                "RelativeRotation" => self.pose.0.rotation = parent.pose.0.rotation,
                "RelativeScale3D" => self.pose.0.scale = parent.pose.0.scale,
                "bAbsoluteLocation" => self.pose.1[0] = parent.pose.1[0],
                "bAbsoluteRotation" => self.pose.1[1] = parent.pose.1[1],
                "bAbsoluteScale" => self.pose.1[2] = parent.pose.1[2],
                _ => {}
            }
        }
        self.keys.extend(parent.keys.iter().cloned());
    }
}

impl FComponentClass {
    /// Index native point and spot templates and their generated class parent.
    fn read(asset: &asset_registry::FAssetData) -> Result<Self, String> {
        let bytes = std::fs::read(&asset.path)
            .map_err(|e| format!("Read {}: {e}", asset.path.display()))?;
        let package =
            FPackage::read(&bytes).map_err(|e| format!("Read {}: {e}", asset.package_name))?;
        let mut class = Self::default();
        let variables = crate::instanced_static_mesh::construction_variables(&bytes, &package)
            .map_err(|e| format!("Light construction script: {e}"))?;
        for (row, item) in package.exports.iter().enumerate() {
            let kind = package
                .object(item.class)
                .map_err(|e| format!("Template type: {e}"))?;
            if kind == "BlueprintGeneratedClass"
                && item.super_index < 0
                && package
                    .object(item.super_index)
                    .is_ok_and(|s| s.ends_with("_C"))
            {
                class.parent = package
                    .imported_package(item.super_index)
                    .map_err(|e| format!("Light superclass: {e}"))?
                    .map(str::to_owned);
            }
            if matches!(
                kind,
                "StaticMeshComponent"
                    | "InstancedStaticMeshComponent"
                    | "SplineMeshComponent"
                    | "SplineComponent"
                    | "SceneComponent"
                    | "CameraComponent"
                    | "CineCameraComponent"
                    | "ArrowComponent"
                    | "PaperSpriteComponent"
                    | "PaperFlipbookComponent"
            ) {
                let id = (row + 1) as i32;
                if let Some(name) = variables
                    .get(&id)
                    .map(String::as_str)
                    .or_else(|| item.name.strip_suffix("_GEN_VARIABLE"))
                {
                    let tags = FPropertyTag::read(&bytes, &package, item)
                        .map_err(|e| format!("Scene template {name}: {e}"))?;
                    let mut pose =
                        FTemplatePose::read(&tags).map_err(|e| format!("Defaults {name}: {e}"))?;
                    if kind == "ArrowComponent" {
                        pose.arrow = crate::arrow::FArrowDefaults::read(&tags)
                            .map_err(|e| format!("Arrow template {name}: {e}"))?;
                    }
                    class.transforms.insert(name.to_owned(), pose);
                    if matches!(kind, "PaperSpriteComponent" | "PaperFlipbookComponent") {
                        let paper = FPaperDefaults::from_tags(&bytes, &package, &tags)
                            .map_err(|e| format!("Paper template {name}: {e}"))?;
                        class.paper.insert(name.to_owned(), paper);
                    }
                }
                continue;
            }
            if !matches!(
                kind,
                "PointLightComponent" | "SpotLightComponent" | "RectLightComponent"
            ) {
                continue;
            }
            let tags = FPropertyTag::read(&bytes, &package, item)
                .map_err(|e| format!("Template {}: {e}", item.name))?;
            let template = FLightTemplate::read(&package, kind, &tags, 0)
                .map_err(|e| format!("Light {}: {e}", item.name))?;
            let name = item
                .name
                .strip_suffix("_GEN_VARIABLE")
                .unwrap_or(&item.name);
            let variable = variables
                .get(&((row + 1) as i32))
                .map_or(name, String::as_str);
            class.components.insert(variable.to_owned(), template);
        }
        Ok(class)
    }
}

impl FComponentArchetypes {
    /// Gather sparse construction-script transforms once per generated class.
    pub(crate) fn poses(
        &mut self,
        package: &FPackage,
        class: i32,
        assets: &[asset_registry::FAssetData],
    ) -> Result<FTemplatePoses, String> {
        let mut poses = FTemplatePoses::new();
        if class >= 0 || !package.object(class).is_ok_and(|s| s.ends_with("_C")) {
            return Ok(poses);
        }
        let mut current = package
            .imported_package(class)
            .map_err(|e| format!("Actor class package: {e}"))?
            .map(str::to_owned);
        let mut visited = BTreeSet::new();
        while let Some(path) = current {
            if !visited.insert(path.clone()) {
                return Err(format!("Circular component template parent {path}"));
            }
            let Some(asset) = assets.iter().find(|a| a.package_name == path) else {
                break;
            };
            let defaults = self
                .classes
                .entry(path)
                .or_insert_with(|| FComponentClass::read(asset))
                .as_ref()
                .map_err(|e| format!("Component class: {e}"))?;
            for (name, pose) in &defaults.transforms {
                poses
                    .entry(name.clone())
                    .and_modify(|p| p.inherit(pose))
                    .or_insert(*pose);
            }
            current = defaults.parent.clone();
        }
        Ok(poses)
    }

    /// Bind Blueprint-created lights to the saved scene hierarchy.
    pub(crate) fn component(
        &mut self,
        bytes: &[u8],
        package: &FPackage,
        item: &FObjectExport,
        attachment: FLightAttachment,
        poses: &FTemplatePoses,
        assets: &[asset_registry::FAssetData],
    ) -> Result<ULocalLightComponent, String> {
        let fields = FPropertyTag::read(bytes, package, item)
            .map_err(|e| format!("Instance fields: {e}"))?;
        let kind = package
            .object(item.class)
            .map_err(|e| format!("Instance class: {e}"))?;
        let mut instance = FLightTemplate::read(package, kind, &fields, attachment.owner)
            .map_err(|e| format!("Instance {}: {e}", item.name))?;
        let owner = ULevel::export(package, item.outer).map_err(|e| format!("Light owner: {e}"))?;
        if owner.class < 0
            && package
                .object(owner.class)
                .map_err(|e| format!("Owner class: {e}"))?
                .ends_with("_C")
        {
            let mut class = package
                .imported_package(owner.class)
                .map_err(|e| format!("Class package: {e}"))?
                .map(str::to_owned);
            let mut seen = BTreeSet::new();
            while let Some(name) = class {
                if !seen.insert(name.clone()) {
                    return Err(format!("Circular light template parent {name}"));
                }
                let Some(asset) = assets.iter().find(|a| a.package_name == name) else {
                    break;
                };
                let table = self
                    .classes
                    .entry(name)
                    .or_insert_with(|| FComponentClass::read(asset))
                    .as_ref()
                    .map_err(|e| format!("Light defaults: {e}"))?;
                if let Some(template) = table.components.get(&item.name) {
                    instance.inherit(template);
                }
                class = table.parent.clone();
            }
        }
        let mut light = instance.defaults;
        light.relative = FLevelMeshComponent::attachment_with_pose(
            bytes,
            package,
            item,
            attachment.root,
            attachment.actor,
            &fields,
            (instance.pose, poses),
        )
        .map_err(|e| format!("Light parent: {e}"))?;
        light.component_name = Some(item.name.clone());
        Ok(light)
    }

    /// Resolve inherited Paper2D defaults across the actor's Blueprint parent chain.
    pub(crate) fn paper_defaults(
        &mut self,
        package: &FPackage,
        owner: i32,
        component: &str,
        assets: &[asset_registry::FAssetData],
    ) -> Result<FPaperDefaults, String> {
        let mut defaults = FPaperDefaults::default();
        let parent = ULevel::export(package, owner).map_err(|e| format!("Paper owner: {e}"))?;
        if parent.class >= 0
            || !package
                .object(parent.class)
                .is_ok_and(|s| s.ends_with("_C"))
        {
            return Ok(defaults);
        }
        let mut current = package
            .imported_package(parent.class)
            .map_err(|e| format!("Paper class package: {e}"))?
            .map(str::to_owned);
        let mut seen = BTreeSet::new();
        while let Some(path) = current {
            if !seen.insert(path.clone()) {
                return Err(format!("Circular Paper2D template parent {path}"));
            }
            let Some(asset) = assets.iter().find(|a| a.package_name == path) else {
                break;
            };
            let table = self
                .classes
                .entry(path)
                .or_insert_with(|| FComponentClass::read(asset))
                .as_ref()
                .map_err(|e| format!("Paper defaults: {e}"))?;
            if let Some(base) = table.paper.get(component) {
                defaults.inherit(base);
            }
            current = table.parent.clone();
        }
        Ok(defaults)
    }
}
