use crate::partition::{FWorldPartitionActorDesc, UWorldPartition};
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use std::collections::BTreeMap;
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

pub(crate) type FDynamicSlots = BTreeMap<String, BTreeMap<usize, i32>>;

#[derive(Default)]
pub struct ULevel {
    pub unlisted_actors: std::collections::BTreeSet<[u32; 4]>,
    pub camera_attachments: Vec<(usize, FTransform)>,
    pub camera_proxies: Vec<crate::camera_component::UCameraProxyMeshComponent>,
    pub arrows: BTreeMap<usize, Vec<crate::arrow::FArrowSceneProxy>>,
    pub material_instances: BTreeMap<i32, crate::materials::UMaterialInstance>,
    pub(crate) dynamic_materials: BTreeMap<usize, FDynamicSlots>,
    pub splines: BTreeMap<i32, std::sync::Arc<crate::spline_component::USplineComponent>>,
    pub actor_exports: Vec<i32>,
    pub attached: BTreeMap<usize, Vec<crate::instanced_static_mesh::FLevelMeshComponent>>,
    pub audio_components: Vec<crate::audio_component::UAudioComponent>,
    pub text: BTreeMap<usize, Vec<crate::text_render::UTextRenderComponent>>,
    pub component_errors: Vec<String>,
    pub meshes: BTreeMap<usize, crate::component::UStaticMeshComponent>,
}

struct FLevelComponent<'a> {
    folder_path: Option<String>,
    listed: bool,
    brush: bool,
    index: i32,
    fields: Vec<FPropertyTag<'a>>,
}

impl ULevel {
    /// Follow the world's serialized persistent level and retain the level's actor order.
    pub fn read(bytes: &[u8], source: usize) -> Result<UWorldPartition, String> {
        Self::read_with_assets(bytes, source, &[]).map_err(|e| format!("Level: {e}"))
    }

    /// Resolve component archetypes from the same asset registry used to open this map.
    pub(crate) fn read_with_assets(
        bytes: &[u8],
        source: usize,
        assets: &[asset_registry::FAssetData],
    ) -> Result<UWorldPartition, String> {
        let mut templates = crate::light_component::FComponentArchetypes::default();
        let mut poses = BTreeMap::new();
        let asset_paths: BTreeMap<&str, &std::path::Path> = assets
            .iter()
            .map(|asset| (asset.package_name.as_str(), asset.path.as_path()))
            .collect();
        let mut next_paper_mid = -1i32;
        let mut paper_mids: BTreeMap<(Option<String>, Vec<Option<String>>), i32> = BTreeMap::new();
        let package = FPackage::read(bytes).map_err(|e| format!("Read map package: {e}"))?;
        let (row, world) = package
            .exports
            .iter()
            .enumerate()
            .find(|(_, e)| e.asset && package.object(e.class) == Ok("World"))
            .ok_or("Missing World asset")?;
        if package.summary.flags & 0x2000 != 0 || package.summary.ue5 < 1010 {
            return Err(format!(
                "Missing versioned world script offsets in {}",
                world.name
            ));
        }
        let mut data =
            Self::native(bytes, world).map_err(|e| format!("Read {}: {e}", world.name))?;
        let index = data
            .i32("PersistentLevel")
            .map_err(|e| format!("World level: {e}"))?;
        let level = Self::export(&package, index).map_err(|e| format!("PersistentLevel: {e}"))?;
        if package.object(level.class) != Ok("Level") || usize::try_from(level.outer) != Ok(row + 1)
        {
            return Err(format!("Invalid level {} in {}", level.name, world.name));
        }
        let mut data =
            Self::native(bytes, level).map_err(|e| format!("Read {}: {e}", level.name))?;
        let count = data
            .count("Actors")
            .map_err(|e| format!("Level actor array: {e}"))?;
        let mut result = UWorldPartition::default();
        let mut persistent = Self::default();
        let mut ids = BTreeMap::new();
        let mut components = Vec::new();
        let mut folder_paths = BTreeMap::new();
        let level_fields = FPropertyTag::read(bytes, &package, level)
            .map_err(|e| format!("Level editor metadata: {e}"))?;
        let script = Self::reference(&level_fields, "LevelScriptActor")
            .map_err(|e| format!("Level script: {e}"))?;
        for slot in 0..count {
            let id = data
                .i32("Actor")
                .map_err(|e| format!("Level slot {slot}: {e}"))?;
            if id == 0 {
                continue;
            }
            let actor =
                Self::export(&package, id).map_err(|e| format!("Actor slot {slot}: {e}"))?;
            if actor.outer != index || ids.contains_key(&id) {
                return Err(format!("Invalid actor {id} at slot {slot}"));
            }
            let (mut desc, root) = Self::actor(bytes, &package, id, actor)
                .map_err(|e| format!("Read {}: {e}", actor.name))?;
            if !root.listed
                || (slot == 1 && root.brush)
                || script == id
                || matches!(
                    desc.class.as_str(),
                    "WorldSettings" | "DefaultPhysicsVolume" | "LevelScriptActor"
                )
            {
                persistent.unlisted_actors.insert(desc.guid);
            }
            if let Some(path) = &root.folder_path {
                desc.folder = crate::actor_folder::UActorFolder::intern_path(
                    &mut result.folders,
                    &mut folder_paths,
                    path,
                )
                .map_err(|e| format!("Folder of {}: {e}", desc.label))?;
            }
            ids.insert(id, desc.guid);
            persistent.actor_exports.push(id);
            components.push(root);
            result.actors.push(desc);
            result.source.push(source);
        }
        for (desc, root) in result.actors.iter_mut().zip(&components) {
            let parent = Self::reference(&root.fields, "AttachParent")
                .map_err(|e| format!("Attachment of {}: {e}", desc.label))?;
            if parent != 0 {
                let component = Self::export(&package, parent)
                    .map_err(|e| format!("Parent of {}: {e}", desc.label))?;
                desc.parent = *ids
                    .get(&component.outer)
                    .ok_or_else(|| format!("Unknown parent owner of {}", desc.label))?;
            }
        }
        result.transforms = UWorldPartition::resolve(&result.actors)
            .map_err(|e| format!("Resolve level transforms: {e}"))?;
        for (i, root) in components.iter().enumerate() {
            persistent
                .register(bytes, &package, &mut result, i, root, assets)
                .map_err(|e| format!("Register {}: {e}", result.actors[i].label))?;
        }
        let owners: BTreeMap<_, _> = persistent
            .actor_exports
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let has_dynamic = package
            .exports
            .iter()
            .any(|item| package.object(item.class) == Ok("MaterialInstanceDynamic"));
        for (j, item) in package.exports.iter().enumerate() {
            let Some(&owner) = owners.get(&item.outer) else {
                continue;
            };
            let kind = package
                .object(item.class)
                .map_err(|e| format!("Owned component {}: {e}", item.name))?;
            if kind == "TextRenderComponent" {
                let root = components[owner].index;
                match crate::text_render::UTextRenderComponent::read(
                    bytes,
                    &package,
                    item,
                    root == (j + 1) as i32,
                    root,
                    result.transforms[owner],
                ) {
                    Ok(text) => persistent.text.entry(owner).or_default().push(text),
                    Err(e) => persistent
                        .component_errors
                        .push(format!("{}.{}: {e}", result.actors[owner].label, item.name)),
                }
                continue;
            }
            if kind == "AudioComponent" {
                persistent.register_audio_component(
                    bytes,
                    (&package, item, (j + 1) as i32, components[owner].index),
                    (owner, &result.actors[owner].label, result.transforms[owner]),
                    &asset_paths,
                );
                continue;
            }
            if kind == "SplineComponent" {
                let root = components[owner].index;
                let index = (j + 1) as i32;
                let fields = FPropertyTag::read(bytes, &package, item)
                    .map_err(|e| format!("Spline {}: {e}", item.name))?;
                if let Some(tag) = fields.iter().find(|t| t.name == "SplineCurves") {
                    let spline = (|| -> Result<_, String> {
                        let curves = crate::spline_component::FSplineCurves::read(&package, tag)
                            .map_err(|e| format!("Spline curves: {e}"))?;
                        let actor = result.transforms[owner];
                        let transform = if index == root {
                            actor
                        } else {
                            let relative =
                                crate::instanced_static_mesh::FLevelMeshComponent::attachment(
                                    bytes, &package, item, root, actor, &fields,
                                )
                                .map_err(|e| format!("Spline attachment: {e}"))?;
                            actor.child(relative, [false; 3])
                        };
                        Ok(crate::spline_component::USplineComponent { curves, transform })
                    })();
                    match spline {
                        Ok(value) => {
                            persistent.splines.insert(index, std::sync::Arc::new(value));
                        }
                        Err(e) => persistent
                            .component_errors
                            .push(format!("{}.{}: {e}", result.actors[owner].label, item.name)),
                    }
                }
                continue;
            }
            let spatial = matches!(
                kind,
                "PointLightComponent"
                    | "SpotLightComponent"
                    | "RectLightComponent"
                    | "DecalComponent"
                    | "StaticMeshComponent"
                    | "InstancedStaticMeshComponent"
                    | "SplineMeshComponent"
                    | "ProceduralMeshComponent"
                    | "PaperSpriteComponent"
                    | "PaperFlipbookComponent"
                    | "CameraComponent"
                    | "CineCameraComponent"
                    | "ArrowComponent"
            );
            if !spatial {
                continue;
            }
            let owner_class = Self::export(&package, item.outer)
                .map_err(|e| format!("Component owner: {e}"))?
                .class;
            let defaults = match poses.entry(owner_class) {
                std::collections::btree_map::Entry::Occupied(row) => row.into_mut(),
                std::collections::btree_map::Entry::Vacant(row) => {
                    let value = match templates.poses(&package, owner_class, assets) {
                        Ok(v) => v,
                        Err(e) => {
                            persistent.component_errors.push(format!(
                                "{} template transforms: {e}",
                                result.actors[owner].label
                            ));
                            Default::default()
                        }
                    };
                    row.insert(value)
                }
            };
            if matches!(
                kind,
                "CameraComponent" | "CineCameraComponent" | "ArrowComponent"
            ) {
                // Native sprite owners construct and configure their own arrow subobjects.
                if kind == "ArrowComponent"
                    && matches!(
                        result.actors[owner].class.as_str(),
                        "PlayerStart" | "DirectionalLight" | "SkyAtmosphere"
                    )
                    && matches!(
                        item.name.as_str(),
                        "Arrow" | "ArrowComponent" | "ArrowComponent0"
                    )
                {
                    continue;
                }
                let fields = FPropertyTag::read(bytes, &package, item)
                    .map_err(|e| format!("Visualization {}: {e}", item.name))?;
                let base = defaults.get(&item.name);
                let visible = fields
                    .iter()
                    .find(|t| t.name == "bVisible")
                    .map(|t| t.flags & 16 != 0)
                    .or_else(|| base.and_then(|p| p.visible));
                if visible == Some(false) {
                    continue;
                }
                let root = components[owner].index;
                let relative = if root == (j + 1) as i32 {
                    FTransform::identity()
                } else {
                    let pose = crate::light_component::FTemplatePose::resolve(&fields, base)
                        .map_err(|e| format!("Visualization pose {}: {e}", item.name))?;
                    crate::instanced_static_mesh::FLevelMeshComponent::attachment_with_pose(
                        bytes,
                        &package,
                        item,
                        root,
                        result.transforms[owner],
                        &fields,
                        (pose, defaults),
                    )
                    .map_err(|e| format!("Visualization attachment {}: {e}", item.name))?
                };
                if kind == "ArrowComponent" {
                    let mut arrow = crate::arrow::FArrowDefaults::read(&fields)
                        .map_err(|e| format!("Arrow {}: {e}", item.name))?;
                    if let Some(base) = base {
                        arrow.inherit(base.arrow);
                    }
                    if let Some(proxy) = arrow.attach(relative) {
                        persistent.arrows.entry(owner).or_default().push(proxy);
                    }
                } else {
                    persistent.camera_attachments.push((owner, relative));
                }
                continue;
            }
            if matches!(
                kind,
                "PointLightComponent" | "SpotLightComponent" | "RectLightComponent"
            ) {
                let root = components[owner].index;
                if root != (j + 1) as i32 {
                    let attachment = crate::light_component::FLightAttachment {
                        owner,
                        root,
                        actor: result.transforms[owner],
                    };
                    match templates.component(bytes, &package, item, attachment, defaults, assets) {
                        Ok(light) => result.local_lights.push(light),
                        Err(e) => persistent.component_errors.push(format!(
                            "{}.{}: Local light: {e}",
                            result.actors[owner].label, item.name
                        )),
                    }
                }
                continue;
            }
            if kind == "DecalComponent" {
                let root = components[owner].index;
                if root != (j + 1) as i32 {
                    let fields = FPropertyTag::read(bytes, &package, item)
                        .map_err(|e| format!("Decal {}: {e}", item.name))?;
                    let actor = result.transforms[owner];
                    match crate::instanced_static_mesh::FLevelMeshComponent::attachment(
                        bytes, &package, item, root, actor, &fields,
                    ) {
                        Ok(relative) => {
                            let world_transform = actor.child(relative, [false; 3]);
                            match crate::decal_component::UDecalComponent::from_package(
                                &package,
                                owner,
                                world_transform,
                                relative,
                                &fields,
                                Some(item.name.clone()),
                            ) {
                                Ok(decal) => result.decals.push(decal),
                                Err(e) => persistent.component_errors.push(format!(
                                    "{}.{}: Decal: {e}",
                                    result.actors[owner].label, item.name
                                )),
                            }
                        }
                        Err(e) => persistent.component_errors.push(format!(
                            "{}.{}: Decal attachment: {e}",
                            result.actors[owner].label, item.name
                        )),
                    }
                }
                continue;
            }
            let root = components[owner].index;
            let id = (j + 1) as i32;
            if has_dynamic {
                persistent
                    .bind_dynamic_materials(owner, bytes, &package, item)
                    .map_err(|e| format!("Dynamic materials {}: {e}", item.name))?;
            }
            if matches!(kind, "PaperSpriteComponent" | "PaperFlipbookComponent") {
                let ctx = crate::instanced_static_mesh::FPaperReadContext {
                    bytes,
                    package: &package,
                    index: id,
                    root,
                    actor: result.transforms[owner],
                    asset_paths: &asset_paths,
                };
                match templates
                    .paper_defaults(&package, item.outer, &item.name, assets)
                    .and_then(|paper_defaults| {
                        crate::instanced_static_mesh::FLevelMeshComponent::read_paper(
                            &ctx,
                            defaults,
                            &paper_defaults,
                        )
                    }) {
                    Ok(Some(paper)) => {
                        persistent.bind_paper_textures(
                            owner,
                            &paper,
                            &mut next_paper_mid,
                            &mut paper_mids,
                        );
                        persistent
                            .attached
                            .entry(owner)
                            .or_default()
                            .push(paper.mesh);
                    }
                    Ok(None) => {}
                    Err(e) => persistent
                        .component_errors
                        .push(format!("{}.{}: {e}", result.actors[owner].label, item.name)),
                }
                continue;
            }
            if root == id && persistent.meshes.contains_key(&owner) {
                continue;
            }
            match crate::instanced_static_mesh::FLevelMeshComponent::read(
                bytes,
                &package,
                id,
                root,
                result.transforms[owner],
                defaults,
            ) {
                Ok(Some(component)) => persistent
                    .attached
                    .entry(owner)
                    .or_default()
                    .push(component),
                Ok(None) => {}
                Err(e) => persistent
                    .component_errors
                    .push(format!("{}.{}: {e}", result.actors[owner].label, item.name)),
            }
        }
        result
            .post_process_volumes
            .sort_by(crate::post_process_volume::APostProcessVolume::compare);
        if let Ok((lvls, vols)) =
            crate::level_streaming::ULevelStreaming::read_map_streaming(bytes, &package)
        {
            result.streaming_levels = lvls;
            result.streaming_volumes = vols;
        }
        if let Ok(Some(wdl)) =
            crate::world_data_layers::AWorldDataLayers::read_from_package(bytes, &package, assets)
        {
            result.data_layer_manager =
                Some(crate::data_layer_manager::UDataLayerManager::from_world_data_layers(wdl));
        }
        result.persistent_level = Some(persistent);
        Ok(result)
    }

    /// Decode an AudioComponent export and resolve any referenced SoundAttenuation asset.
    fn register_audio_component(
        &mut self,
        bytes: &[u8],
        (package, item, id, root): (&FPackage, &FObjectExport, i32, i32),
        (owner, label, actor): (usize, &str, FTransform),
        asset_paths: &BTreeMap<&str, &std::path::Path>,
    ) {
        let read = || -> Result<_, String> {
            let tags =
                FPropertyTag::read(bytes, package, item).map_err(|e| format!("Audio tags: {e}"))?;
            let (relative, world_transform) = if id == root {
                (FTransform::identity(), actor)
            } else {
                let rel = crate::instanced_static_mesh::FLevelMeshComponent::attachment(
                    bytes, package, item, root, actor, &tags,
                )?;
                (rel, actor.child(rel, [false; 3]))
            };
            let mut comp = crate::audio_component::UAudioComponent::from_package(
                package,
                owner,
                world_transform,
                relative,
                &tags,
                Some(item.name.clone()),
            )?;
            comp.resolve_attenuation(&|name| Ok(asset_paths.get(name).map(|p| p.to_path_buf())))?;
            Ok(comp)
        };
        match read() {
            Ok(comp) => self.audio_components.push(comp),
            Err(e) => self
                .component_errors
                .push(format!("{label}.{}: {e}", item.name)),
        }
    }

    /// Attach per-sprite texture parameters to each Paper2D component material slot.
    fn bind_paper_textures(
        &mut self,
        owner: usize,
        paper: &crate::instanced_static_mesh::FPaperAttachment,
        next_mid: &mut i32,
        cache: &mut BTreeMap<(Option<String>, Vec<Option<String>>), i32>,
    ) {
        if paper.baked_texture.is_none() && !paper.additional_textures.iter().any(Option::is_some) {
            return;
        }
        let params =
            Self::sprite_texture_parameters(&paper.baked_texture, &paper.additional_textures);
        let section_count = paper.mesh.overrides.as_ref().map_or(1, Vec::len);
        for slot in 0..section_count {
            let existing = self
                .dynamic_materials
                .get(&owner)
                .and_then(|m| m.get(&paper.mesh.name))
                .and_then(|s| s.get(&slot))
                .copied();
            let mid = self.resolve_paper_mid(
                existing,
                &params,
                (&paper.baked_texture, &paper.additional_textures),
                next_mid,
                cache,
            );
            self.dynamic_materials
                .entry(owner)
                .or_default()
                .entry(paper.mesh.name.clone())
                .or_default()
                .insert(slot, mid);
        }
    }

    /// Reuse or merge a synthetic MID carrying sprite texture overrides.
    fn resolve_paper_mid(
        &mut self,
        existing: Option<i32>,
        params: &[crate::materials::FMaterialOverride],
        key: (&Option<String>, &Vec<Option<String>>),
        next_mid: &mut i32,
        cache: &mut BTreeMap<(Option<String>, Vec<Option<String>>), i32>,
    ) -> i32 {
        if let Some(id) = existing {
            let mut instance = self
                .material_instances
                .get(&id)
                .cloned()
                .unwrap_or_default();
            for param in params {
                if !instance
                    .parameters
                    .iter()
                    .any(|p| p.info.name.eq_ignore_ascii_case(&param.info.name))
                {
                    instance.parameters.push(param.clone());
                }
            }
            let synthetic = *next_mid;
            *next_mid -= 1;
            self.material_instances.insert(synthetic, instance);
            return synthetic;
        }
        if let Some(&cached) = cache.get(&(key.0.clone(), key.1.clone())) {
            return cached;
        }
        let synthetic = *next_mid;
        *next_mid -= 1;
        self.material_instances.insert(
            synthetic,
            crate::materials::UMaterialInstance {
                parameters: params.to_vec(),
                ..Default::default()
            },
        );
        cache.insert((key.0.clone(), key.1.clone()), synthetic);
        synthetic
    }
    /// Build SpriteTexture and SpriteAdditionalTexture_* parameter overrides for Paper2D samplers.
    fn sprite_texture_parameters(
        baked_tex: &Option<String>,
        extra_texs: &[Option<String>],
    ) -> Vec<crate::materials::FMaterialOverride> {
        let mut params = Vec::new();
        let make = |name: String, path: String| crate::materials::FMaterialOverride {
            info: crate::materials::FMaterialParameterInfo {
                name,
                association: "GlobalParameter".to_owned(),
                index: -1,
            },
            value: crate::materials::FMaterialParameterValue::Texture(Some(path)),
        };
        if let Some(tex) = baked_tex {
            params.push(make("SpriteTexture".to_owned(), tex.clone()));
        }
        for (i, slot) in extra_texs.iter().enumerate() {
            if let Some(tex) = slot {
                params.push(make(format!("SpriteAdditionalTexture_{i}"), tex.clone()));
            }
        }
        params
    }

    /// Record map-local MID identities separately from the parent material package paths.
    fn bind_dynamic_materials(
        &mut self,
        owner: usize,
        bytes: &[u8],
        package: &FPackage,
        item: &FObjectExport,
    ) -> Result<(), String> {
        let tags =
            FPropertyTag::read(bytes, package, item).map_err(|e| format!("Override tags: {e}"))?;
        let ids = crate::component::UStaticMeshComponent::material_indices(&tags)
            .map_err(|e| format!("Material array: {e}"))?;
        for (slot, index) in ids.into_iter().enumerate() {
            if index <= 0 {
                continue;
            }
            let target = Self::export(package, index).map_err(|e| format!("Slot {slot}: {e}"))?;
            if package.object(target.class) == Ok("MaterialInstanceDynamic") {
                if let std::collections::btree_map::Entry::Vacant(entry) =
                    self.material_instances.entry(index)
                {
                    let instance =
                        crate::materials::UMaterialInstance::read_dynamic(bytes, package, target)
                            .map_err(|e| format!("Read slot {slot} instance {index}: {e}"))?;
                    entry.insert(instance);
                }
                self.dynamic_materials
                    .entry(owner)
                    .or_default()
                    .entry(item.name.clone())
                    .or_default()
                    .insert(slot, index);
            }
        }
        Ok(())
    }

    /// Bound native object reads to the export after tagged properties and the optional object GUID.
    pub(crate) fn native<'a>(
        bytes: &'a [u8],
        object: &FObjectExport,
    ) -> Result<FArchive<'a>, String> {
        let range = object
            .offset
            .checked_add(object.script.end)
            .zip(object.offset.checked_add(object.size))
            .and_then(|(start, end)| bytes.get(start as usize..end as usize))
            .ok_or("Invalid native export range")?;
        let mut data = FArchive::new(range);
        if data
            .boolean()
            .map_err(|e| format!("Object GUID marker: {e}"))?
        {
            data.guid().map_err(|e| format!("Object GUID: {e}"))?;
        }
        Ok(data)
    }

    /// Validate a signed package index before following a level-owned export.
    pub(crate) fn export(package: &FPackage, index: i32) -> Result<&FObjectExport, String> {
        usize::try_from(index)
            .ok()
            .and_then(|id| id.checked_sub(1))
            .and_then(|row| package.exports.get(row))
            .ok_or_else(|| format!("Invalid local export {index}"))
    }

    /// Resolve optional object properties with a null default.
    pub(crate) fn reference(fields: &[FPropertyTag<'_>], name: &str) -> Result<i32, String> {
        fields.iter().find(|f| f.name == name).map_or(Ok(0), |f| {
            f.object_index().map_err(|e| format!("Read {name}: {e}"))
        })
    }

    /// Decode a large-world coordinate triplet or use the native component default.
    pub(crate) fn vector(
        fields: &[FPropertyTag<'_>],
        name: &str,
        default: [f64; 3],
    ) -> Result<[f64; 3], String> {
        let Some(tag) = fields.iter().find(|f| f.name == name) else {
            return Ok(default);
        };
        let value = if tag.data.len() == 12 {
            crate::materials::FMaterialParameterValue::components::<3>(tag.data)
                .map_err(|e| format!("Legacy {name}: {e}"))?
                .map(f64::from)
        } else {
            FArchive::new(tag.data)
                .doubles::<3>()
                .map_err(|e| format!("Read {name}: {e}"))?
        };
        if !value.iter().all(|v| v.is_finite()) {
            return Err(format!("Invalid {name}"));
        }
        Ok(value)
    }

    /// Decode a scene component pose and its independent absolute-axis flags.
    pub(crate) fn transform(
        fields: &[FPropertyTag<'_>],
    ) -> Result<(FTransform, [bool; 3]), String> {
        let relative = FTransform {
            translation: Self::vector(fields, "RelativeLocation", [0.; 3])
                .map_err(|e| format!("Location: {e}"))?,
            rotation: FQuat::from_rotator(
                Self::vector(fields, "RelativeRotation", [0.; 3])
                    .map_err(|e| format!("Rotation: {e}"))?,
            ),
            scale: Self::vector(fields, "RelativeScale3D", [1.; 3])
                .map_err(|e| format!("Scale: {e}"))?,
        };
        let absolute = ["bAbsoluteLocation", "bAbsoluteRotation", "bAbsoluteScale"]
            .map(|name| fields.iter().any(|f| f.name == name && f.flags & 16 != 0));
        Ok((relative, absolute))
    }

    /// Recover component transforms from an external package predating descriptor transforms.
    pub(crate) fn external_actor(
        path: &std::path::Path,
        guid: [u32; 4],
        class: &str,
    ) -> Result<FWorldPartitionActorDesc, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let package =
            FPackage::read(&bytes).map_err(|e| format!("Parse {}: {e}", path.display()))?;
        for (row, export) in package.exports.iter().enumerate() {
            if package
                .object(export.class)
                .map_err(|e| format!("Class of {}: {e}", export.name))?
                != class
            {
                continue;
            }
            let (desc, _) = Self::actor(&bytes, &package, (row + 1) as i32, export)
                .map_err(|e| format!("Read {}: {e}", export.name))?;
            if desc.guid == guid {
                return Ok(desc);
            }
        }
        Err(format!("Missing external {class} {guid:x?}"))
    }

    /// Index each actor by its serialized GUID and decode its owned root exactly once.
    fn actor<'a>(
        bytes: &'a [u8],
        package: &FPackage,
        id: i32,
        actor: &FObjectExport,
    ) -> Result<(FWorldPartitionActorDesc, FLevelComponent<'a>), String> {
        let tags =
            FPropertyTag::read(bytes, package, actor).map_err(|e| format!("Actor tags: {e}"))?;
        let guid = tags
            .iter()
            .find(|f| f.name == "ActorGuid")
            .ok_or("Missing ActorGuid")?;
        let guid = FArchive::new(guid.data)
            .guid()
            .map_err(|e| format!("ActorGuid: {e}"))?;
        let label = tags
            .iter()
            .find(|f| f.name == "ActorLabel")
            .map(|f| FArchive::new(f.data).string())
            .transpose()
            .map_err(|e| format!("ActorLabel: {e}"))?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| actor.name.clone());
        let index =
            Self::reference(&tags, "RootComponent").map_err(|e| format!("Root of {label}: {e}"))?;
        let fields = if index == 0 {
            Vec::new()
        } else {
            let root = Self::export(package, index).map_err(|e| format!("Root of {label}: {e}"))?;
            if root.outer != id {
                return Err(format!("Foreign root {}", root.name));
            }
            FPropertyTag::read(bytes, package, root).map_err(|e| format!("Root tags: {e}"))?
        };
        let (relative, absolute) =
            Self::transform(&fields).map_err(|e| format!("Root transform: {e}"))?;
        let runtime = if index != 0
            && package
                .object(Self::export(package, index)?.class)
                .map_err(|e| format!("Root class of {label}: {e}"))?
                == "BrushComponent"
        {
            crate::body::UBodySetup::bounds(bytes, package, &fields, "BrushBodySetup")
                .map_err(|e| format!("Brush bounds of {label}: {e}"))?
        } else {
            None
        };
        let class = package
            .object(actor.class)
            .map_err(|e| format!("Actor class: {e}"))?
            .to_owned();
        let desc = FWorldPartitionActorDesc {
            guid,
            class,
            label,
            relative,
            editor: runtime.clone(),
            runtime,
            parent: [0; 4],
            folder: [0; 4],
            absolute,
            is_spatially_loaded: false,
            runtime_grid: None,
            data_layers: Vec::new(),
        };
        let folder_path = tags
            .iter()
            .find(|f| f.name == "FolderPath")
            .map(|f| package.names.resolve(&mut FArchive::new(f.data)))
            .transpose()
            .map_err(|e| format!("FolderPath of {}: {e}", desc.label))?
            .filter(|name| !name.is_empty() && name != "None");
        let listed = tags
            .iter()
            .filter(|t| matches!(t.name.as_str(), "bListedInSceneOutliner" | "bEditable"))
            .all(|t| t.flags & 16 != 0);
        let brush = desc.class == "Brush"
            && index != 0
            && Self::reference(&tags, "Brush").map_err(|e| format!("Builder brush: {e}"))? != 0;
        Ok((
            desc,
            FLevelComponent {
                index,
                fields,
                folder_path,
                listed,
                brush,
            },
        ))
    }

    /// Instantiate registered scene components using the shared map name and import tables.
    fn register(
        &mut self,
        bytes: &[u8],
        package: &FPackage,
        world: &mut UWorldPartition,
        i: usize,
        component: &FLevelComponent<'_>,
        assets: &[asset_registry::FAssetData],
    ) -> Result<(), String> {
        if component.index == 0 {
            return Ok(());
        }
        let root =
            Self::export(package, component.index).map_err(|e| format!("Resolve root: {e}"))?;
        let fields = &component.fields;
        let actor = &world.actors[i];
        match package
            .object(root.class)
            .map_err(|e| format!("Component class: {e}"))?
        {
            "StaticMeshComponent" => {
                if let Some(mut mesh) = crate::component::UStaticMeshComponent::from_fields(
                    bytes, package, &root.name, fields,
                )
                .map_err(|e| format!("Static mesh: {e}"))?
                {
                    mesh.export = component.index;
                    self.meshes.insert(i, mesh);
                }
            }
            "DirectionalLightComponent" => world.lights.push(
                crate::directional_light::UDirectionalLightComponent::from_package(
                    package,
                    fields,
                    i,
                    world.transforms[i].rotation,
                )
                .map_err(|e| format!("Sun: {e}"))?,
            ),
            "SkyLightComponent" => world.sky_lights.push(
                crate::sky_light::USkyLightComponent::from_package(package, i, fields)
                    .map_err(|e| format!("Sky light: {e}"))?,
            ),
            "PointLightComponent" | "SpotLightComponent" | "RectLightComponent" => {
                world.local_lights.push(
                    crate::local_light::ULocalLightComponent::from_package(
                        package,
                        i,
                        package
                            .object(root.class)
                            .map_err(|e| format!("Light class: {e}"))?,
                        fields,
                    )
                    .map_err(|e| format!("Local light: {e}"))?,
                )
            }
            "DecalComponent" => world.decals.push(
                crate::decal_component::UDecalComponent::from_package(
                    package,
                    i,
                    world.transforms[i],
                    FTransform::identity(),
                    fields,
                    None,
                )
                .map_err(|e| format!("Decal: {e}"))?,
            ),
            "ExponentialHeightFogComponent" => world.fogs.push(
                crate::height_fog::UExponentialHeightFogComponent::from_package(package, fields, i)
                    .map_err(|e| format!("Fog: {e}"))?,
            ),
            "SkyAtmosphereComponent" => world.atmospheres.push(
                crate::sky_atmosphere::USkyAtmosphereComponent::from_fields(fields, i)
                    .map_err(|e| format!("Atmosphere: {e}"))?,
            ),
            "SceneCaptureComponent2D" => world.scene_captures.push((
                i,
                crate::scene_capture_component_2d::USceneCaptureComponent2D::read(package, fields)
                    .map_err(|e| format!("SceneCaptureComponent2D: {e}"))?,
            )),
            "CapsuleComponent" if actor.class == "PlayerStart" => world.capsules.push(
                crate::capsule::UCapsuleComponent::player_start(i, fields)
                    .map_err(|e| format!("Spawn capsule: {e}"))?,
            ),
            "BrushComponent" if actor.class == "AudioVolume" => world.audio_volumes.push(
                crate::audio_volume::AAudioVolume::read(
                    bytes,
                    actor,
                    world.transforms[i],
                    &|name| {
                        Ok(assets
                            .iter()
                            .find(|a| a.package_name == name)
                            .map(|a| a.path.clone()))
                    },
                )
                .map_err(|e| format!("AudioVolume: {e}"))?,
            ),
            "BrushComponent" if actor.class == "PostProcessVolume" => {
                world.post_process_volumes.push(
                    crate::post_process_volume::APostProcessVolume::read(
                        bytes,
                        actor,
                        world.transforms[i],
                        assets,
                    )
                    .map_err(|e| format!("Volume: {e}"))?,
                )
            }
            "BrushComponent" => {
                if let Some(volume) = crate::volume::FLevelVolume::read(
                    bytes,
                    Some(package),
                    actor,
                    world.transforms[i],
                )
                .map_err(|e| format!("Level volume {}: {e}", actor.label))?
                {
                    world.volumes.push(volume);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
