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
pub(crate) struct FLightTemplates {
    classes: BTreeMap<String, Result<FLightClass, String>>,
}

#[derive(Default)]
struct FLightClass {
    components: BTreeMap<String, FLightTemplate>,
    parent: Option<String>,
}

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
                "IndirectLightingIntensity" => {
                    child.indirect_lighting_intensity = base.indirect_lighting_intensity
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

impl FLightClass {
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
            if !matches!(kind, "PointLightComponent" | "SpotLightComponent") {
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

impl FLightTemplates {
    /// Bind Blueprint-created lights to the saved scene hierarchy.
    pub(crate) fn component(
        &mut self,
        bytes: &[u8],
        package: &FPackage,
        item: &FObjectExport,
        attachment: FLightAttachment,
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
                    .or_insert_with(|| FLightClass::read(asset))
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
            instance.pose,
        )
        .map_err(|e| format!("Light parent: {e}"))?;
        light.component_name = Some(item.name.clone());
        Ok(light)
    }
}
