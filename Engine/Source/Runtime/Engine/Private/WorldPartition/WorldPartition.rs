#[path = "WorldPartitionActorDescArchive.rs"]
mod archive;
#[path = "WorldPartitionActorDesc.rs"]
mod desc;
use archive::Guid;
use asset_registry::FAssetData;
pub use desc::{FWorldPartitionActorDesc, FWorldPartitionRelativeBounds};
use std::collections::{BTreeMap, BTreeSet};
use ue_core::transform::FTransform;

#[derive(Default)]
pub struct UWorldPartition {
    pub persistent_level: Option<crate::level::ULevel>,
    pub actors: Vec<FWorldPartitionActorDesc>,
    pub folders: BTreeMap<Guid, crate::actor_folder::UActorFolder>,
    pub post_process_volumes: Vec<crate::post_process_volume::APostProcessVolume>,
    pub audio_volumes: Vec<crate::audio_volume::AAudioVolume>,
    pub volumes: Vec<crate::volume::FLevelVolume>,
    pub sky_lights: Vec<crate::sky_light::USkyLightComponent>,
    pub fogs: Vec<crate::height_fog::UExponentialHeightFogComponent>,
    pub atmospheres: Vec<crate::sky_atmosphere::USkyAtmosphereComponent>,
    pub local_lights: Vec<crate::local_light::ULocalLightComponent>,
    pub decals: Vec<crate::decal_component::UDecalComponent>,
    pub ies_profiles:
        BTreeMap<String, std::sync::Arc<crate::texture_light_profile::UTextureLightProfile>>,
    pub light_functions:
        BTreeMap<String, std::sync::Arc<crate::material_compiler::FMaterialProgram>>,
    pub lights: Vec<crate::directional_light::UDirectionalLightComponent>,
    pub capsules: Vec<crate::capsule::UCapsuleComponent>,
    pub runtime_bounds: bool,
    pub transforms: Vec<FTransform>,
    pub source: Vec<usize>,
    pub data_layer_manager: Option<crate::data_layer_manager::UDataLayerManager>,
    pub runtime_hash_set:
        Option<crate::world_partition_runtime_hash_set::UWorldPartitionRuntimeHashSet>,
    pub streaming_levels: Vec<crate::level_streaming::ULevelStreaming>,
    pub streaming_volumes: Vec<crate::level_streaming::ALevelStreamingVolume>,
    pub scene_captures: Vec<(
        usize,
        crate::scene_capture_component_2d::USceneCaptureComponent2D,
    )>,
}

impl UWorldPartition {
    /// Identify editor actors with a transformable sprite root and no mesh instance.
    pub fn has_sprite(&self, index: usize) -> bool {
        self.actors.get(index).is_some_and(|desc| {
            crate::billboard::UBillboardComponent::resource(&desc.class).is_some()
        })
    }

    /// Allow transform tools to operate on editor components without a runtime mesh.
    pub fn has_editor_primitive(&self, index: usize) -> bool {
        self.has_sprite(index)
            || self.persistent_level.as_ref().is_some_and(|level| {
                level.arrows.contains_key(&index)
                    || level.camera_proxies.iter().any(|p| p.owner == index)
            })
    }

    /// Collect instance descriptors in the selected map's external actor namespace.
    pub fn load(assets: &[FAssetData], package: &str) -> Result<Self, String> {
        let path = package
            .strip_prefix("/Game/")
            .ok_or_else(|| format!("Invalid game map path {package}"))?;
        let prefix = format!("/Game/__ExternalActors__/{path}/");
        let folders = crate::actor_folder::UActorFolder::load(assets, path)
            .map_err(|e| format!("Map {package} folders failed: {e}"))?;
        let mut result = Self {
            folders,
            ..Self::default()
        };
        for (i, a) in assets
            .iter()
            .enumerate()
            .filter(|(_, a)| a.package_name.starts_with(&prefix))
        {
            for record in &a.records {
                if let Some(text) = record.tags.get("ActorMetaData") {
                    let mut desc = FWorldPartitionActorDesc::decode_in(
                        text,
                        record.object_name(),
                        Some(&a.path),
                    )
                    .map_err(|e| format!("Invalid descriptor {}: {e}", a.package_name))?;
                    if let Some(label) = record.tags.get("ActorLabel") {
                        desc.label.clone_from(label);
                    }
                    result.actors.push(desc);
                    result.source.push(i);
                }
            }
        }
        result.transforms = Self::resolve(&result.actors)
            .map_err(|e| format!("Map {package} attachments failed: {e}"))?;
        for (i, a) in result.actors.iter().enumerate().filter(|(_, a)| {
            matches!(
                a.class.as_str(),
                "DirectionalLight"
                    | "PointLight"
                    | "SpotLight"
                    | "RectLight"
                    | "SkyLight"
                    | "SkyAtmosphere"
                    | "ExponentialHeightFog"
                    | "PlayerStart"
                    | "PostProcessVolume"
                    | "BlockingVolume"
                    | "CullDistanceVolume"
                    | "LightmassImportanceVolume"
                    | "LightmassCharacterIndirectDetailVolume"
                    | "PainCausingVolume"
                    | "PhysicsVolume"
                    | "PrecomputedVisibilityVolume"
                    | "PrecomputedVisibilityOverrideVolume"
            )
        }) {
            let path = &assets[result.source[i]].path;
            let bytes = std::fs::read(path)
                .map_err(|e| format!("Component package {} read failed: {e}", path.display()))?;
            if matches!(a.class.as_str(), "PointLight" | "SpotLight" | "RectLight") {
                result.local_lights.push(
                    crate::local_light::ULocalLightComponent::read(&bytes, a.guid, i, &a.class)
                        .map_err(|e| format!("Local light {}: {e}", a.label))?,
                );
                continue;
            }
            if a.class == "DecalActor" {
                result.decals.push(
                    crate::decal_component::UDecalComponent::read(
                        &bytes,
                        a.guid,
                        i,
                        result.transforms[i],
                    )
                    .map_err(|e| format!("Decal {}: {e}", a.label))?,
                );
                continue;
            }
            if a.class == "PostProcessVolume" {
                let volume = crate::post_process_volume::APostProcessVolume::read(
                    &bytes,
                    a,
                    result.transforms[i],
                    assets,
                )
                .map_err(|e| format!("Post process volume {}: {e}", a.label))?;
                result.post_process_volumes.push(volume);
                continue;
            }
            if let Some(volume) =
                crate::volume::FLevelVolume::read(&bytes, None, a, result.transforms[i])
                    .map_err(|e| format!("Level volume {}: {e}", a.label))?
            {
                result.volumes.push(volume);
                continue;
            }
            if a.class == "PlayerStart" {
                result.capsules.push(
                    crate::capsule::UCapsuleComponent::read(&bytes, a.guid, i)
                        .map_err(|e| format!("PlayerStart {} failed: {e}", a.label))?,
                );
                continue;
            }
            if a.class == "SkyLight" {
                result.sky_lights.push(
                    crate::sky_light::USkyLightComponent::read(&bytes, a.guid, i)
                        .map_err(|e| format!("Sky light {} failed: {e}", a.label))?,
                );
                continue;
            }
            if a.class == "ExponentialHeightFog" {
                result.fogs.push(
                    crate::height_fog::UExponentialHeightFogComponent::read(&bytes, a.guid, i)
                        .map_err(|e| format!("Fog {} failed: {e}", a.label))?,
                );
                continue;
            }
            if a.class == "SkyAtmosphere" {
                result.atmospheres.push(
                    crate::sky_atmosphere::USkyAtmosphereComponent::read(&bytes, a.guid, i)
                        .map_err(|e| format!("Sky {} failed: {e}", a.label))?,
                );
                continue;
            }
            result.lights.push(
                crate::directional_light::UDirectionalLightComponent::read(
                    &bytes,
                    a.guid,
                    i,
                    result.transforms[i].rotation,
                )
                .map_err(|e| format!("Light {} failed: {e}", a.label))?,
            );
        }
        result
            .post_process_volumes
            .sort_by(crate::post_process_volume::APostProcessVolume::compare);
        Self::populate_partition_metadata(&mut result, assets, package)?;
        Ok(result)
    }

    /// Populate DataLayers, streaming sublevels, and WorldPartitionRuntimeHashSet cells.
    fn populate_partition_metadata(
        result: &mut Self,
        assets: &[FAssetData],
        package: &str,
    ) -> Result<(), String> {
        let mut loaded_data_layers = None;
        for (slot, &asset_idx) in result.source.iter().enumerate() {
            let Some(a) = assets.get(asset_idx) else {
                continue;
            };
            if result.actors.get(slot).is_some_and(|d| {
                matches!(
                    d.class.as_str(),
                    "StaticMeshActor" | "Actor" | "WorldDataLayers" | "InstancedFoliageActor"
                ) || d.class.ends_with("_C")
            }) && let Ok(bytes) = std::fs::read(&a.path)
                && let Ok(pkg) = core_uobject::package::FPackage::read(&bytes)
            {
                if loaded_data_layers.is_none()
                    && let Ok(Some(wdl)) =
                        crate::world_data_layers::AWorldDataLayers::read_from_package(
                            &bytes, &pkg, assets,
                        )
                {
                    loaded_data_layers = Some(
                        crate::data_layer_manager::UDataLayerManager::from_world_data_layers(wdl),
                    );
                }
                Self::read_actor_datalayer_tags(&bytes, &pkg, &mut result.actors[slot]);
            }
        }
        if let Some(map) = assets
            .iter()
            .find(|a| a.class == "World" && a.package_name == package)
            && let Ok(bytes) = std::fs::read(&map.path)
            && let Ok(pkg) = core_uobject::package::FPackage::read(&bytes)
        {
            if let Ok((lvls, vols)) =
                crate::level_streaming::ULevelStreaming::read_map_streaming(&bytes, &pkg)
            {
                result.streaming_levels = lvls;
                result.streaming_volumes = vols;
            }
            if let Ok(Some(mut hs)) =
                crate::world_partition_runtime_hash_set::UWorldPartitionRuntimeHashSet::read_from_map(
                    &bytes, &pkg,
                )
            {
                hs.build_cells(result);
                result.runtime_hash_set = Some(hs);
            }
        }
        result.data_layer_manager = loaded_data_layers;
        Ok(())
    }

    /// Extract DataLayerAssets, bIsSpatiallyLoaded, and RuntimeGrid from external actor exports.
    fn read_actor_datalayer_tags(
        bytes: &[u8],
        pkg: &core_uobject::package::FPackage,
        desc: &mut FWorldPartitionActorDesc,
    ) {
        use core_uobject::property::FPropertyTag;
        use ue_core::archive::FArchive;
        for exp in &pkg.exports {
            if let Ok(tags) = FPropertyTag::read(bytes, pkg, exp) {
                if let Some(tag) = tags.iter().find(|t| t.name == "bIsSpatiallyLoaded") {
                    desc.is_spatially_loaded = tag.flags & 16 != 0;
                }
                if let Some(tag) = tags.iter().find(|t| t.name == "RuntimeGrid")
                    && let Ok(name) = pkg.names.resolve(&mut FArchive::new(tag.data))
                    && name != "None"
                {
                    desc.runtime_grid = Some(name);
                }
                if let Some(tag) = tags.iter().find(|t| t.name == "DataLayerAssets") {
                    let mut ar = FArchive::new(tag.data);
                    if let Ok(n) = ar.count("DataLayerAssets") {
                        for _ in 0..n {
                            if let Ok(idx) = ar.i32("DataLayerAsset ref")
                                && let Ok(Some(soft)) = pkg.soft_object_path(bytes, idx)
                                && !soft.package_name.is_empty()
                                && !desc.data_layers.contains(&soft.package_name)
                            {
                                desc.data_layers.push(soft.package_name);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Resolve referenced IES photometric profiles and light function programs for local lights.
    /// Compile unique decal material assets once and attach shader programs to decal components.
    pub fn resolve_decals(
        &mut self,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        let mut compiled = BTreeMap::<
            String,
            Option<std::sync::Arc<crate::material_compiler::FMaterialProgram>>,
        >::new();
        for decal in &mut self.decals {
            let Some(path) = decal.decal_material.as_deref() else {
                continue;
            };
            if let Some(entry) = compiled.get(path) {
                decal.material_program = entry.clone();
                continue;
            }
            let program = match resolve(path)
                .map_err(|e| format!("Resolve decal material {path}: {e}"))?
            {
                Some(file) => match crate::material_input::FMaterialGraph::load_program(
                    &file,
                    Some(path),
                    resolve,
                ) {
                    Ok(program) => Some(std::sync::Arc::new(program)),
                    Err(e) => {
                        tracing::warn!(material=%path, reason=%e, "Decal material compilation skipped");
                        None
                    }
                },
                None => None,
            };
            compiled.insert(path.to_owned(), program.clone());
            decal.material_program = program;
        }
        Ok(())
    }

    /// Resolve and decode IES light profile textures referenced by local lights.
    pub fn resolve_local_lights(
        &mut self,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        for light in &mut self.local_lights {
            if let Some(path) = light.ies_profile.clone() {
                if !self.ies_profiles.contains_key(&path) {
                    let file = resolve(&path)
                        .map_err(|e| format!("IES lookup {path}: {e}"))?
                        .ok_or_else(|| format!("Missing IES profile {path}"))?;
                    let bytes = std::fs::read(&file)
                        .map_err(|e| format!("Read {}: {e}", file.display()))?;
                    let profile = crate::texture_light_profile::UTextureLightProfile::read(&bytes)
                        .map_err(|e| format!("Decode IES {path}: {e}"))?;
                    self.ies_profiles
                        .insert(path.clone(), std::sync::Arc::new(profile));
                }
                let profile = &self.ies_profiles[&path];
                light.ies_brightness = Some(profile.brightness);
                light.ies_multiplier = profile.texture_multiplier;
            }
            if let Some(path) = light.light_function_material.clone()
                && !self.light_functions.contains_key(&path)
            {
                let file = resolve(&path)
                    .map_err(|e| format!("Light function lookup {path}: {e}"))?
                    .ok_or_else(|| format!("Missing light function {path}"))?;
                let program = crate::material_input::FMaterialGraph::load_program(
                    &file,
                    Some(&path),
                    resolve,
                )
                .map_err(|e| format!("Light function {path}: {e}"))?;
                self.light_functions
                    .insert(path, std::sync::Arc::new(program));
            }
        }
        Ok(())
    }

    /// Decode and cache imported post-process textures, cubemaps, and blendable materials.
    pub fn resolve_post_process_volumes(
        &mut self,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(), String> {
        let mut cache = BTreeMap::new();
        let mut cubemaps = BTreeMap::new();
        let mut materials = BTreeMap::new();
        for volume in &mut self.post_process_volumes {
            volume
                .overrides
                .resolve_media(&mut cache, &mut cubemaps, &mut materials, resolve)
                .map_err(|e| format!("Resolve volume {:x?}: {e}", volume.guid))?;
        }
        Ok(())
    }

    /// Compose parent transforms iteratively and reject missing or cyclic references.
    pub fn resolve(actors: &[FWorldPartitionActorDesc]) -> Result<Vec<FTransform>, String> {
        let mut ids = BTreeMap::<Guid, usize>::new();
        for (i, a) in actors.iter().enumerate() {
            if a.guid == [0; 4] || ids.insert(a.guid, i).is_some() {
                return Err(format!("Invalid or repeated actor ID {:x?}", a.guid));
            }
        }
        let mut computed = vec![false; actors.len()];
        let mut transforms: Vec<_> = actors.iter().map(|a| a.relative).collect();
        for i in 0..actors.len() {
            let mut visited = BTreeSet::new();
            let mut chain = Vec::new();
            let mut current = i;
            while !computed[current] {
                if !visited.insert(current) {
                    return Err(format!("Cycle at {}", actors[current].label));
                }
                let a = &actors[current];
                if a.parent == [0; 4] {
                    computed[current] = true;
                    break;
                }
                chain.push(current);
                current = *ids
                    .get(&a.parent)
                    .ok_or_else(|| format!("Missing parent of {}", a.label))?;
            }
            for child in chain.into_iter().rev() {
                transforms[child] =
                    transforms[current].child(actors[child].relative, actors[child].absolute);
                computed[child] = true;
                current = child;
            }
        }
        Ok(transforms)
    }
}
