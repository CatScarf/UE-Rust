#[path = "../../Private/ActorFolder.rs"]
pub mod actor_folder;
#[path = "../../Private/Animation/AnimBlueprintGeneratedClass.rs"]
pub mod anim_blueprint_generated_class;
#[path = "../../Private/Animation/AnimSequence.rs"]
pub mod anim_sequence;
#[path = "../../Private/Animation/AnimSync.rs"]
pub mod anim_sync;
#[path = "../../Private/Components/ArrowComponent.rs"]
pub mod arrow;
#[path = "../../Private/Audio.rs"]
pub mod audio;
#[path = "../../Private/Components/AudioComponent.rs"]
pub mod audio_component;
#[path = "../../Private/AudioVolume.rs"]
pub mod audio_volume;
#[path = "../../Private/Components/BillboardComponent.rs"]
pub mod billboard;
#[path = "../../Private/Animation/BlendSpace.rs"]
pub mod blend_space;
#[path = "../../Private/Animation/BonePose.rs"]
pub mod bone_pose;
#[path = "BookMark.rs"]
mod bookmark;
#[path = "../../Private/Camera/CameraComponent.rs"]
pub mod camera_component;
#[path = "../../Private/Camera/CameraStackTypes.rs"]
pub mod camera_stack_types;
#[path = "CanvasRenderTarget2D.rs"]
pub mod canvas_render_target_2d;
#[path = "../../Private/Components/CapsuleComponent.rs"]
pub mod capsule;
#[path = "../../Private/UnrealClient.rs"]
pub mod client;
#[path = "../../Public/WorldPartition/DataLayer/DataLayerAsset.rs"]
pub mod data_layer_asset;
#[path = "../../Public/WorldPartition/DataLayer/DataLayerInstance.rs"]
pub mod data_layer_instance;
#[path = "../../Public/WorldPartition/DataLayer/DataLayerManager.rs"]
pub mod data_layer_manager;
#[path = "../../Private/KismetArrayLibrary.rs"]
mod kismet_array;
#[path = "../../Private/KismetMathLibrary.rs"]
pub mod kismet_math;
#[path = "../Kismet/KismetRenderingLibrary.rs"]
pub mod kismet_rendering;
#[path = "../../Private/LatentActionManager.rs"]
pub mod latent;
#[path = "LevelStreaming.rs"]
pub mod level_streaming;
#[path = "../../Private/PlayerCameraManager.rs"]
pub mod player_camera_manager;
#[path = "../../Private/Animation/ReferenceSkeleton.rs"]
pub mod reference_skeleton;
#[path = "../Components/SceneCaptureComponent2D.rs"]
pub mod scene_capture_component_2d;
#[path = "../../Private/Slate/SceneViewport.rs"]
mod scene_viewport;
#[path = "../../Private/SkeletalMesh.rs"]
pub mod skeletal_mesh;
#[path = "../../Private/Components/SkeletalMeshComponent.rs"]
pub mod skeletal_mesh_component;
#[path = "../../Private/SkeletalMeshModel.rs"]
pub mod skeletal_mesh_model;
#[path = "../../Private/Animation/Skeleton.rs"]
pub mod skeleton;
#[path = "../../Private/SkinnedMeshCPUSkinning.rs"]
pub mod skinned_mesh_cpu_skinning;
#[path = "../../Private/SoundAttenuation.rs"]
pub mod sound_attenuation;
#[path = "../../Private/SoundCue.rs"]
pub mod sound_cue;
#[path = "../../Private/SoundWave.rs"]
pub mod sound_wave;
#[path = "../../Private/GameFramework/SpringArmComponent.rs"]
pub mod spring_arm_component;
#[path = "TextureRenderTarget.rs"]
pub mod texture_render_target;
#[path = "TextureRenderTarget2D.rs"]
pub mod texture_render_target_2d;
#[path = "../../Public/WorldPartition/DataLayer/WorldDataLayers.rs"]
pub mod world_data_layers;
#[path = "../../Public/WorldPartition/WorldPartitionRuntimeHash.rs"]
pub mod world_partition_runtime_hash;
#[path = "../../Public/WorldPartition/RuntimeHashSet/WorldPartitionRuntimeHashSet.rs"]
pub mod world_partition_runtime_hash_set;
pub use scene_viewport::{FCameraInput, FSceneViewport};
#[path = "../../Private/LegacyScreenPercentageDriver.rs"]
pub mod screen_percentage;
pub use bookmark::UBookMark;
#[path = "../GameFramework/WorldSettings.rs"]
mod world_settings;
pub use paper2d;
pub use world_settings::AWorldSettings;
#[path = "../../Private/Components/DecalComponent.rs"]
pub mod decal_component;
#[path = "../../Public/SceneProxies/DecalSceneProxy.rs"]
pub mod decal_scene_proxy;
#[path = "../../Private/Components/DirectionalLightComponent.rs"]
pub mod directional_light;
#[path = "EngineTypes.rs"]
pub mod engine_types;
#[path = "../../Public/Rendering/ExponentialHeightFogData.rs"]
pub mod exponential_height_fog_data;
#[path = "../../Private/Components/ExponentialHeightFogComponent.rs"]
pub mod height_fog;
#[path = "../../Private/Components/LightComponent.rs"]
mod light_component;
#[path = "../../Private/Lights/LightUnitConversion.rs"]
mod light_units;
#[path = "../../Private/Components/LocalLightComponent.rs"]
pub mod local_light;
#[path = "../../Public/MaterialCompiler.rs"]
pub mod material_compiler;
#[path = "../../Private/Materials/MaterialExpressionIO.rs"]
pub mod material_input;
pub use render_assets::material_parameter_collection;
#[path = "../../Private/PrimitiveDrawingUtils.rs"]
pub mod primitive_drawing;
#[path = "../../Private/Components/RectLightComponent.rs"]
pub mod rect_light;
#[path = "../../Private/Components/SkyAtmosphereComponent.rs"]
pub mod sky_atmosphere;
#[path = "../../Public/Rendering/SkyAtmosphereCommonData.rs"]
pub mod sky_atmosphere_common_data;
#[path = "../../Private/Components/SkyLightComponent.rs"]
pub mod sky_light;
#[path = "StaticMesh.rs"]
pub mod static_material;
#[path = "TextureLightProfile.rs"]
pub mod texture_light_profile;
pub use render_assets as materials;
#[path = "../../Private/DefaultTextures.rs"]
pub mod default_textures;
#[path = "EngineBaseTypes.rs"]
mod types;
pub use types::{ESceneTextureId, EViewModeIndex};
#[path = "../../Private/PhysicsEngine/BodySetup.rs"]
pub mod body;
#[path = "../../Private/PhysicsEngine/BodyInstance.rs"]
pub mod body_instance;
#[path = "../PhysicsEngine/BoxElem.rs"]
pub mod box_elem;
#[path = "../../Private/Collision/CollisionProfile.rs"]
pub mod collision_profile;
#[path = "../../Private/Components/StaticMeshComponent.rs"]
pub mod component;
#[path = "../PhysicsEngine/ConvexElem.rs"]
pub mod convex;
#[path = "../../Private/Font.rs"]
pub mod font;
#[path = "../../Private/InstancedStaticMesh.rs"]
pub mod instanced_static_mesh;
#[path = "../../Private/Level.rs"]
pub mod level;
#[path = "../../Private/LevelActor.rs"]
mod level_actor;
#[path = "../../Private/StaticMesh.rs"]
pub mod mesh;
#[path = "../../Private/MeshCardBuild.rs"]
mod mesh_card_build;
#[path = "../../Private/WorldPartition/WorldPartition.rs"]
pub mod partition;
#[path = "../../Private/PostProcessVolume.rs"]
pub mod post_process_volume;
#[path = "../../Private/Components/PrimitiveComponent.rs"]
pub mod primitive_component;
#[path = "../../Private/PrimitiveSceneProxy.rs"]
pub mod primitive_scene_proxy;
#[path = "../../Private/Rendering/RayTracingWPO.rs"]
pub mod ray_tracing_wpo;
#[path = "../../Private/Scene.rs"]
mod scene;
#[path = "../Components/SceneComponent.rs"]
pub mod scene_component;
#[path = "../../Public/ShowFlags.rs"]
mod show_flags;
#[path = "../../Public/SpanAllocator.rs"]
pub mod span_allocator;
#[path = "../../Private/Components/SplineComponent.rs"]
pub mod spline_component;
#[path = "../../Private/Components/SplineMeshComponent.rs"]
pub mod spline_mesh_component;
#[path = "../../Private/SplineMeshSceneProxyDesc.rs"]
pub mod spline_mesh_scene_proxy_desc;
#[path = "../../Private/Components/TextRenderComponent.rs"]
pub mod text_render;
pub use engine_core as scalability;
pub use show_flags::FEngineShowFlags;
#[path = "../../Public/SceneView.rs"]
mod scene_view;
#[path = "../GameFramework/Volume.rs"]
pub mod volume;
pub use scene::{EAutoExposureMethod, EReflectionMethod, FAmbientCubemapEntry};
pub use scene::{
    FPostProcessSettings, FPostProcessTexture2D, FPostProcessTextureCube, FWeightedBlendable,
};
pub use scene_view::{FMaterialPreview, FSceneView, FViewMatrices};
#[path = "../GameFramework/Actor.rs"]
mod actor;
#[path = "../../Private/ActorEditorUtils.rs"]
pub mod actor_editor_utils;
#[path = "../../Private/BlueprintGeneratedClass.rs"]
pub mod blueprint_generated_class;
#[path = "../../Private/Character.rs"]
pub mod character;
#[path = "../../Private/Components/CharacterMovementComponent.rs"]
pub mod character_movement;
pub use curves::curve_float;
#[path = "../../Private/GameModeBase.rs"]
pub mod game_mode_base;
#[path = "../../Private/Components/InputComponent.rs"]
pub mod input_component;
#[path = "../../Private/InputDelegateBinding.rs"]
pub mod input_delegate_binding;
#[path = "../../Private/InputSettings.rs"]
pub mod input_settings;
#[path = "../../Private/Particles/ParticleSystem.rs"]
pub mod particle_system;
#[path = "../../Private/Pawn.rs"]
pub mod pawn;
#[path = "../../Private/UserInterface/PlayerInput.rs"]
pub mod player_input;
#[path = "../../Private/Collision/SceneQuery.rs"]
pub mod scene_query;
#[path = "../../Private/Components/SphereComponent.rs"]
pub mod sphere_component;
#[path = "../../Private/Collision/StaticMeshCollision.rs"]
mod static_mesh_collision;
#[path = "../../Private/Timeline.rs"]
pub mod timeline;
#[path = "../../Private/TimerManager.rs"]
pub mod timer_manager;
#[path = "../../Private/UserInterfaceSettings.rs"]
pub mod user_interface_settings;
#[path = "../../Private/Collision/WorldCollision.rs"]
mod world_collision;
pub use actor::AActor;

#[derive(Default)]
pub struct UWorld {
    pub near_clip_plane: Option<f32>,
    pub modified: bool,
    pub actors: Vec<AActor>,
    serial: usize,
    retired: std::collections::BTreeMap<usize, (bool, Option<mesh::FStaticMeshInstance>)>,
    hidden_editor: std::collections::BTreeSet<usize>,
    pub partition: Option<partition::UWorldPartition>,
    pub geometry: Option<mesh::FStaticMeshScene>,
    pub editor_sprites: Vec<billboard::FSpriteSceneProxy>,
    pub sprite_lights: Vec<particle_system::FParticleLight>,
    pub mesh_particles: Vec<particle_system::FMeshParticle>,
    pub instance_components:
        std::collections::BTreeMap<usize, Vec<scene_component::USceneComponent>>,
    pub roots: std::collections::BTreeMap<usize, scene_component::USceneComponent>,
    pub settings: AWorldSettings,
    pub map_name: Option<String>,
    pub map_package: Option<String>,
    pub editor_views: Vec<Option<FLevelViewportInfo>>,
    pub bookmarks: [Option<UBookMark>; UBookMark::MAPPED],
}

impl UWorld {
    /// Return the perspective slot of the serialized level viewport array.
    pub fn perspective_view(&self) -> Option<FLevelViewportInfo> {
        self.editor_views.get(3).copied().flatten()
    }

    /// Blend registered volumes in world order before applying view-specific overrides.
    pub fn post_process_settings(
        &self,
        origin: [f32; 3],
        mut settings: FPostProcessSettings,
    ) -> FPostProcessSettings {
        if let Some(partition) = &self.partition {
            for volume in &partition.post_process_volumes {
                volume.apply(origin, &mut settings);
            }
        }
        settings
    }

    /// Load the map actor index from partition descriptors or the persistent level export.
    pub fn bounds(
        assets: &[asset_registry::FAssetData],
        map: &asset_registry::FAssetData,
    ) -> Result<Option<Self>, String> {
        if map.class != "World" {
            return Err(format!("{} is not a World", map.name));
        }
        let mut partition = if map.package_name.starts_with("/Game/") {
            partition::UWorldPartition::load(assets, &map.package_name)
                .map_err(|e| format!("Failed to read {} actors: {e}", map.name))?
        } else {
            partition::UWorldPartition::default()
        };
        if partition.actors.is_empty()
            && map
                .path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("umap"))
        {
            let source = assets
                .iter()
                .position(|asset| asset.path == map.path)
                .ok_or_else(|| format!("Map {} missing from registry", map.name))?;
            let bytes = std::fs::read(&map.path)
                .map_err(|e| format!("Read {}: {e}", map.path.display()))?;
            partition = level::ULevel::read_with_assets(&bytes, source, assets)
                .map_err(|e| format!("Persistent level {}: {e}", map.name))?;
        }
        if partition.actors.is_empty() {
            return Ok(None);
        }
        let mut scene = Self {
            partition: Some(partition),
            map_name: Some(map.name.clone()),
            map_package: Some(map.package_name.clone()),
            ..Default::default()
        };
        scene
            .set_runtime_bounds(false)
            .map_err(|e| format!("Editor bounds failed: {e}"))?;
        Ok(Some(scene))
    }

    /// Rebuild the current partition view from either the editor or runtime descriptor boxes.
    pub fn set_runtime_bounds(&mut self, runtime: bool) -> Result<(), String> {
        let partition = self.partition.as_mut().ok_or("No active partition")?;
        let mut actors = Vec::new();
        for (a, &transform) in partition.actors.iter().zip(&partition.transforms) {
            let bounds = if runtime { &a.runtime } else { &a.editor };
            let (center, size) = bounds
                .as_ref()
                .map_or((transform.translation, [0.; 3]), |b| b.world_box(transform));
            let location = center.map(|x| x as f32);
            let size = size.map(|x| x as f32);
            if !location.iter().chain(&size).all(|x| x.is_finite()) {
                return Err(format!("Actor {} exceeds viewport coordinates", a.label));
            }
            let visible = a.class == "StaticMeshActor" && size.iter().all(|&x| x > 0.);
            actors.push(AActor {
                label: a.label.clone(),
                location,
                size,
                visible,
            });
        }
        if !actors.iter().any(|a| a.visible) {
            for a in &mut actors {
                a.visible = a.size.iter().all(|&x| x > 0.);
            }
        }
        partition.runtime_bounds = runtime;
        self.retired.clear();
        self.geometry = None;
        self.actors = actors;
        self.hide_enclosure();
        Ok(())
    }

    /// Display only decoded triangles with their own broad-phase extents.
    pub fn show_geometry(&mut self, mut scene: mesh::FStaticMeshScene) -> Result<(), String> {
        if self.partition.is_none() || scene.components.len() != self.actors.len() {
            return Err("Geometry rows do not match the current map".into());
        }
        if scene.triangles() == 0 {
            let brush_only = scene.unresolved.is_empty()
                && self.partition.as_ref().is_some_and(|p| {
                    p.persistent_level
                        .as_ref()
                        .is_some_and(|l| l.meshes.is_empty() && l.attached.is_empty())
                        && p.actors.iter().any(|a| {
                            matches!(
                                a.class.as_str(),
                                "Brush"
                                    | "AtmosphericFog"
                                    | "SkyAtmosphere"
                                    | "DirectionalLight"
                                    | "SkyLight"
                                    | "WorldSettings"
                            )
                        })
                });
            if brush_only {
                self.retired.clear();
                self.geometry = Some(scene);
                return Ok(());
            }
            return Err(format!(
                "No supported {:?} geometry. {}",
                scene.mode,
                scene
                    .unresolved
                    .first()
                    .map_or("No mesh references", String::as_str)
            ));
        }
        for (index, instance) in scene.components.iter_mut().enumerate() {
            if let Some(root) = instance.as_mut().and_then(|mesh| mesh.root.take()) {
                self.roots.entry(index).or_insert(root);
            }
        }
        if let Some(partition) = &self.partition
            && !partition.volumes.is_empty()
        {
            for (i, component) in scene.components.iter_mut().enumerate() {
                if let Some(shape) = component
                    && let Some(&transform) = partition.transforms.get(i)
                {
                    shape.apply_cull_distances(&partition.volumes, transform);
                }
            }
        }
        for (a, component) in self.actors.iter_mut().zip(&scene.components) {
            if let Some(shape) = component {
                a.location = shape.center;
                a.size = shape.size;
                a.visible = shape.resource().is_none_or(|m| m.sky_terms == 0);
            } else {
                a.size = [0.; 3];
                a.visible = false;
            }
        }
        self.retired.clear();
        self.geometry = Some(scene);
        if self
            .partition
            .as_ref()
            .is_none_or(|p| p.persistent_level.is_none())
        {
            self.hide_enclosure();
        }
        self.apply_data_layer_visibility();
        Ok(())
    }

    /// Filter actor visibility by active DataLayers on partitioned worlds.
    pub fn apply_data_layer_visibility(&mut self) {
        let Some(partition) = &self.partition else {
            return;
        };
        let Some(mgr) = &partition.data_layer_manager else {
            return;
        };
        for (i, desc) in partition.actors.iter().enumerate() {
            if let Some(actor) = self.actors.get_mut(i)
                && !desc.data_layers.is_empty()
            {
                let renderable = self.geometry.as_ref().is_none_or(|g| {
                    g.components
                        .get(i)
                        .and_then(Option::as_ref)
                        .is_some_and(|shape| shape.resource().is_none_or(|m| m.sky_terms == 0))
                });
                actor.visible = !self.retired.contains_key(&i)
                    && renderable
                    && mgr.is_actor_visible(&desc.data_layers);
            }
        }
    }

    /// Identify valid sublevel maps that intentionally contain only Brush or lighting actors.
    pub fn is_brush_or_lighting_sublevel(&self) -> bool {
        self.geometry
            .as_ref()
            .is_some_and(|g| g.triangles() == 0 && g.unresolved.is_empty())
            && self.partition.as_ref().is_some_and(|p| {
                p.persistent_level
                    .as_ref()
                    .is_some_and(|l| l.meshes.is_empty() && l.attached.is_empty())
                    && p.actors.iter().any(|a| {
                        matches!(
                            a.class.as_str(),
                            "Brush"
                                | "AtmosphericFog"
                                | "SkyAtmosphere"
                                | "DirectionalLight"
                                | "SkyLight"
                                | "WorldSettings"
                        )
                    })
            })
    }

    /// Query WorldPartitionRuntimeHashSet against streaming sources and update actor visibility.
    pub fn apply_partition_streaming(
        &mut self,
        sources: &[world_partition_runtime_hash::FWorldPartitionStreamingSource],
    ) -> Option<world_partition_runtime_hash_set::FWorldPartitionStreamingUpdate> {
        let partition = self.partition.as_mut()?;
        let mut hash_set = partition.runtime_hash_set.take()?;
        let update =
            hash_set.query_streaming(sources, partition.data_layer_manager.as_ref(), partition);
        let visible_set: std::collections::BTreeSet<usize> =
            update.visible_actors.iter().copied().collect();
        for (i, actor) in self.actors.iter_mut().enumerate() {
            let has_mesh = self
                .geometry
                .as_ref()
                .and_then(|g| g.components.get(i))
                .is_some_and(Option::is_some);
            actor.visible = has_mesh && visible_set.contains(&i);
        }
        partition.runtime_hash_set = Some(hash_set);
        Some(update)
    }

    /// Evaluate LevelStreamingVolumes and return package names of visible sublevels.
    pub fn active_streaming_sublevels(&mut self, view_points: &[[f64; 3]]) -> Vec<String> {
        let Some(partition) = self.partition.as_mut() else {
            return Vec::new();
        };
        if !view_points.is_empty() {
            level_streaming::ULevelStreaming::evaluate_streaming(
                &mut partition.streaming_levels,
                &partition.streaming_volumes,
                view_points,
            );
        }
        partition
            .streaming_levels
            .iter()
            .filter(|l| l.should_be_loaded && l.should_be_visible && !l.world_asset.is_empty())
            .map(|l| l.world_asset.clone())
            .collect()
    }

    /// Hide an opaque enclosing shape when it would obscure every other visible actor.
    fn hide_enclosure(&mut self) {
        let Some((center, size)) = self.frame(None) else {
            return;
        };
        if self.actors.iter().filter(|a| a.visible).count() < 2 {
            return;
        }
        for a in self.actors.iter_mut().filter(|a| a.visible) {
            if (0..3).all(|i| {
                let error = (a.location[i] - center[i]).abs() * 2. + (a.size[i] - size[i]).abs();
                error <= size[i] * 4. * f32::EPSILON
            }) {
                a.visible = false;
                break;
            }
        }
    }

    /// Read transient Outliner state independently of component rendering flags.
    pub fn editor_visibility(&self, index: usize) -> Option<bool> {
        self.actors
            .get(index)
            .map(|_| !self.hidden_editor.contains(&index))
    }

    /// Swap transient editor visibility without changing serialized actor data.
    pub fn exchange_visibility(&mut self, index: usize, visible: &mut bool) {
        *visible = if *visible {
            !self.hidden_editor.remove(&index)
        } else {
            self.hidden_editor.insert(index)
        };
    }

    /// Keep transient visibility aligned when deleting an actor from a loose scene.
    pub fn remove_actor(&mut self, index: usize) {
        self.actors.remove(index);
        let roots = self.roots.split_off(&index);
        self.roots.extend(
            roots
                .into_iter()
                .filter(|(id, _)| *id != index)
                .map(|(id, value)| (id - 1, value)),
        );
        let components = self.instance_components.split_off(&index);
        self.instance_components.extend(
            components
                .into_iter()
                .filter(|(id, _)| *id != index)
                .map(|(id, value)| (id - 1, value)),
        );
        let tail = self.hidden_editor.split_off(&index);
        self.hidden_editor
            .extend(tail.into_iter().filter(|&i| i != index).map(|i| i - 1));
    }

    /// Unregister gameplay geometry and collision together while preserving the editor's actor slot.
    pub(crate) fn retire_actor(&mut self, index: usize, destroyed: bool) -> Result<(), String> {
        if destroyed == self.retired.contains_key(&index) {
            return Ok(());
        }
        let actor = self
            .actors
            .get_mut(index)
            .ok_or_else(|| format!("Missing actor slot {index}"))?;
        let slot = self
            .geometry
            .as_mut()
            .map(|g| g.components.get_mut(index).ok_or("Invalid component slot"))
            .transpose()
            .map_err(|e| format!("Actor {index}: {e}"))?;
        if destroyed {
            let mesh = slot.and_then(Option::take);
            self.retired.insert(index, (actor.visible, mesh));
            actor.visible = false;
        } else if let Some((visible, mesh)) = self.retired.remove(&index) {
            if let Some(slot) = slot {
                *slot = mesh
            }
            actor.visible = visible;
        }
        Ok(())
    }

    /// Read component visibility without treating environment actors as solid bounds.
    pub fn visibility(&self, index: usize) -> Option<bool> {
        let actor = self.actors.get(index)?;
        if let Some(p) = &self.partition {
            if let Some(local) = p
                .local_lights
                .iter()
                .find(|l| l.owner == index && l.component_name.is_none())
            {
                return Some(local.visible);
            }
            if let Some(light) = p.lights.iter().find(|l| l.owner == index) {
                return Some(light.visible);
            }
            if let Some(l) = p.sky_lights.iter().find(|l| l.owner == index) {
                return Some(l.visible);
            }
            if let Some(sky) = p.atmospheres.iter().find(|s| s.owner == index) {
                return Some(sky.visible);
            }
            if let Some(fog) = p.fogs.iter().find(|f| f.owner == index) {
                return Some(fog.visible);
            }
        }
        self.has_bounds(index).then_some(actor.visible)
    }

    /// Route editor visibility changes to the owning scene component.
    pub fn set_visibility(&mut self, index: usize, visible: bool) {
        if let Some(p) = &mut self.partition {
            if let Some(local) = p
                .local_lights
                .iter_mut()
                .find(|l| l.owner == index && l.component_name.is_none())
            {
                local.visible = visible;
                return;
            }
            if let Some(light) = p.lights.iter_mut().find(|l| l.owner == index) {
                light.visible = visible;
                return;
            }
            if let Some(l) = p.sky_lights.iter_mut().find(|l| l.owner == index) {
                l.visible = visible;
                return;
            }
            if let Some(sky) = p.atmospheres.iter_mut().find(|s| s.owner == index) {
                sky.visible = visible;
                return;
            }
            if let Some(fog) = p.fogs.iter_mut().find(|f| f.owner == index) {
                fog.visible = visible;
                return;
            }
        }
        if self.has_bounds(index)
            && let Some(actor) = self.actors.get_mut(index)
        {
            actor.visible = visible;
        }
    }

    /// Return the transform pivot independently of the mesh bounds center.
    pub fn pivot(&self, index: usize) -> [f32; 3] {
        self.partition
            .as_ref()
            .and_then(|p| p.transforms.get(index))
            .map_or_else(
                || self.actors[index].location,
                |t| t.translation.map(|x| x as f32),
            )
    }

    /// Test whether a row has geometry that can be displayed and picked.
    pub fn has_bounds(&self, index: usize) -> bool {
        if let Some(scene) = &self.geometry {
            return scene
                .components
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|c| c.resource().is_none_or(|m| m.sky_terms == 0));
        }
        self.actors
            .get(index)
            .is_some_and(|a| a.size.iter().all(|&d| d > 0.))
    }

    /// Return a viewport center and extent for all visible geometry or one row.
    pub fn frame(&self, selection: Option<usize>) -> Option<([f32; 3], [f32; 3])> {
        match selection {
            Some(row) => self.frame_actors([row]),
            None => self.frame_actors((0..self.actors.len()).filter(|&i| self.actors[i].visible)),
        }
    }

    /// Resolve editor bounds independently of mesh availability for explicitly selected actors.
    fn focus_bounds(&self, row: usize) -> Option<([f32; 3], [f32; 3])> {
        let actor = self.actors.get(row)?;
        if actor.visible {
            return Some((actor.location, actor.size));
        }
        let partition = self.partition.as_ref()?;
        if let Some(camera) = partition
            .persistent_level
            .as_ref()
            .and_then(|level| level.camera_proxies.iter().find(|p| p.owner == row))
        {
            return Some(camera.mesh.render_bounds());
        }
        let descriptor = partition.actors.get(row)?;
        let transform = *partition.transforms.get(row)?;
        let (center, size) = descriptor
            .editor
            .as_ref()
            .map_or((transform.translation, [0.; 3]), |bounds| {
                bounds.world_box(transform)
            });
        let center = center.map(|value| value as f32);
        let size = size.map(|value| value as f32);
        center
            .iter()
            .chain(&size)
            .all(|value| value.is_finite())
            .then_some((center, size))
    }

    /// Accumulate selected world bounds without including intervening outliner rows.
    pub fn frame_actors(
        &self,
        rows: impl IntoIterator<Item = usize>,
    ) -> Option<([f32; 3], [f32; 3])> {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for i in rows {
            let Some((location, size)) = self.focus_bounds(i) else {
                continue;
            };
            for axis in 0..3 {
                low[axis] = low[axis].min(location[axis] - size[axis] * 0.5);
                high[axis] = high[axis].max(location[axis] + size[axis] * 0.5);
            }
        }
        if low[0] > high[0] {
            return None;
        }
        Some((
            std::array::from_fn(|i| (low[i] + high[i]) * 0.5),
            std::array::from_fn(|i| high[i] - low[i]),
        ))
    }

    /// Add a box primitive and return its current outliner row.
    pub fn spawn_box(&mut self, name: &str, location: [f32; 3], size: [f32; 3]) -> usize {
        self.serial += 1;
        let mut label = name.to_owned();
        if self.actors.iter().any(|a| a.label == label) {
            label = format!("{name}_{}", self.serial);
        }
        self.actors.push(AActor {
            label,
            location,
            size,
            visible: true,
        });
        self.actors.len() - 1
    }

    /// Create the initial editable floor and test object.
    pub fn basic() -> Self {
        let mut world = Self::default();
        world.spawn_box("Floor", [0., 0., -10.], [1000., 1000., 20.]);
        world.spawn_box("Cube", [0., 0., 50.], [100., 100., 100.]);
        world
    }
}

#[derive(Clone, Copy, Debug, core_uobject_macros::UStruct)]
pub struct FLevelViewportInfo {
    pub cam_position: [f32; 3],
    pub cam_rotation: [f32; 3],
}

impl FLevelViewportInfo {
    /// Inspect the world's serialized editor camera array without loading other exports.
    pub fn read(bytes: &[u8]) -> Result<Vec<Option<Self>>, String> {
        let package = core_uobject::package::FPackage::read(bytes)
            .map_err(|e| format!("World package failed: {e}"))?;
        if package.summary.ue5 < 1010 {
            return Ok(Vec::new());
        }
        for export in package.exports.iter().filter(|e| e.asset) {
            if package
                .object(export.class)
                .map_err(|e| format!("World class failed: {e}"))?
                != "World"
            {
                continue;
            }
            let properties = core_uobject::property::FPropertyTag::read(bytes, &package, export)
                .map_err(|e| format!("World properties failed: {e}"))?;
            let Some(views) = properties.iter().find(|t| t.name == "EditorViews") else {
                return Ok(Vec::new());
            };
            let rows = views
                .structures(&package.names, package.summary.ue5, "LevelViewportInfo")
                .map_err(|e| format!("EditorViews failed: {e}"))?;
            return rows
                .iter()
                .enumerate()
                .map(|(i, row)| Self::from_fields(row).map_err(|e| format!("View {i} failed: {e}")))
                .collect();
        }
        Ok(Vec::new())
    }

    /// Read one large-world vector or rotator, including omitted zero defaults.
    pub(crate) fn vector(
        fields: &[core_uobject::property::FPropertyTag<'_>],
        key: &str,
        kind: &str,
    ) -> Result<[f32; 3], String> {
        let Some(tag) = fields.iter().find(|t| t.name == key) else {
            return Ok([0.; 3]);
        };
        if tag.types.first().map(String::as_str) != Some("StructProperty")
            || tag.types.get(1).map(String::as_str) != Some(kind)
            || tag.data.len() != 24
        {
            return Err(format!("Expected {kind} for {key}"));
        }
        let values = ue_core::archive::FArchive::new(tag.data)
            .doubles::<3>()
            .map_err(|e| format!("{key} components failed: {e}"))?
            .map(|v| v as f32);
        if !values.iter().all(|v| v.is_finite()) {
            return Err(format!("Out of range {key}"));
        }
        Ok(values)
    }

    /// Read large-world vectors and rotators in their serialized component order.
    pub fn from_fields(
        fields: &[core_uobject::property::FPropertyTag<'_>],
    ) -> Result<Option<Self>, String> {
        if !fields
            .iter()
            .any(|t| matches!(t.name.as_str(), "CamPosition" | "CamRotation"))
        {
            return Ok(None);
        }
        let cam_position = Self::vector(fields, "CamPosition", "Vector")
            .map_err(|e| format!("Camera position failed: {e}"))?;
        let cam_rotation = Self::vector(fields, "CamRotation", "Rotator")
            .map_err(|e| format!("Camera rotation failed: {e}"))?;
        Ok(Some(Self {
            cam_position,
            cam_rotation,
        }))
    }
}
