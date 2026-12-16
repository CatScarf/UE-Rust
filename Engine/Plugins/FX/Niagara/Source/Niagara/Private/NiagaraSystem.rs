use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::archive::FArchive;

#[path = "../Classes/NiagaraDataInterfaceArrayFloat.rs"]
pub mod array_float;
#[path = "../Classes/NiagaraDataInterfaceArrayInt.rs"]
pub mod array_int;
#[path = "../Classes/NiagaraDataInterfaceArrayNiagaraID.rs"]
pub mod array_niagara_id;
#[path = "NiagaraDataInterfaceAudioOscilloscope.rs"]
pub mod audio_oscilloscope;
#[path = "NiagaraDataInterfaceAudioSpectrum.rs"]
pub mod audio_spectrum;
#[path = "NiagaraDataInterfaceColorCurve.rs"]
pub mod color_curve;
#[path = "../Classes/NiagaraDataSetCompiledData.rs"]
pub mod compiled_data;
#[path = "NiagaraDataInterfaceCurlNoise.rs"]
pub mod curl_noise;
#[path = "../Public/NiagaraDataChannelVariableBuffer.rs"]
pub mod data_channel_variable_buffer;
#[path = "../Classes/NiagaraDataSetAccessor.rs"]
pub mod data_set_accessor;
#[path = "NiagaraDataSet.rs"]
pub mod dataset;
#[path = "../Public/NiagaraDeferredMethodQueue.rs"]
pub mod deferred_method_queue;
#[path = "NiagaraEmitter.rs"]
mod emitter;
#[path = "DataInterface/NiagaraDataInterfaceEmitterProperties.rs"]
pub mod emitter_properties;
#[path = "../Classes/NiagaraGPUSortInfo.rs"]
pub mod gpu_sort_info;
#[path = "../Classes/NiagaraGraphCachedDataBase.rs"]
pub mod graph_cached_data_base;
#[path = "NiagaraDataInterfaceGrid2DCollection.rs"]
pub mod grid2d;
#[path = "NiagaraDataInterfaceGrid3DCollection.rs"]
pub mod grid3d;
#[path = "NiagaraDataInterfaceMeshCommon.rs"]
pub mod mesh_common;
#[path = "NiagaraMeshRendererProperties.rs"]
pub mod mesh_props;
#[path = "MovieScene/MovieSceneNiagaraSystemTrackTemplate.rs"]
pub mod movie_scene_niagara_system_track_template;
#[path = "DataInterface/NDIRenderTargetSimCacheData.rs"]
pub mod ndi_render_target_sim_cache_data;
#[path = "NDISkeletalMesh_BoneSampling.rs"]
pub mod ndi_skeletal_mesh_bone_sampling;
#[path = "NDISkeletalMesh_TriangleSampling.rs"]
pub mod ndi_skeletal_mesh_triangle_sampling;
#[path = "NDISkeletalMesh_VertexSampling.rs"]
pub mod ndi_skeletal_mesh_vertex_sampling;
#[path = "NiagaraDataInterfaceNeighborGrid3D.rs"]
pub mod neighbor_grid3d;
#[path = "../Internal/NiagaraAnalytics.rs"]
pub mod niagara_analytics;
#[path = "NiagaraAsyncCompile.rs"]
pub mod niagara_async_compile;
#[path = "NiagaraAsyncGpuTraceHelper.rs"]
pub mod niagara_async_gpu_trace_helper;
#[path = "NiagaraDataInterfaceAudioPlayer.rs"]
pub mod niagara_audio_player;
#[path = "NiagaraBakerSettings.rs"]
pub mod niagara_baker_settings;
#[path = "../Classes/NiagaraCollision.rs"]
pub mod niagara_collision;
#[path = "NiagaraCommon.rs"]
pub mod niagara_common;
#[path = "NiagaraCompilationTypes.rs"]
pub mod niagara_compilation_types;
#[path = "NiagaraComponent.rs"]
pub mod niagara_component;
#[path = "NiagaraComponentPool.rs"]
pub mod niagara_component_pool;
#[path = "NiagaraComponentRendererProperties.rs"]
pub mod niagara_component_renderer_properties;
#[path = "NiagaraComponentSettings.rs"]
pub mod niagara_component_settings;
#[path = "NiagaraComputeExecutionContext.rs"]
pub mod niagara_compute_execution_context;
#[path = "NiagaraConstants.rs"]
pub mod niagara_constants;
#[path = "NiagaraDataChannel.rs"]
pub mod niagara_data_channel;
#[path = "NiagaraDataChannelAccessor.rs"]
pub mod niagara_data_channel_accessor;
#[path = "../Public/NiagaraDataChannelCommon.rs"]
pub mod niagara_data_channel_common;
#[path = "NiagaraDataChannelData.rs"]
pub mod niagara_data_channel_data;
#[path = "NiagaraDataChannelDebugUtilities.rs"]
pub mod niagara_data_channel_debug_utilities;
#[path = "NiagaraDataChannelFunctionLibrary.rs"]
pub mod niagara_data_channel_function_library;
#[path = "NiagaraDataChannelGameData.rs"]
pub mod niagara_data_channel_game_data;
#[path = "NiagaraDataChannel_GameplayBurst.rs"]
pub mod niagara_data_channel_gameplay_burst;
#[path = "NiagaraDataChannel_Islands.rs"]
pub mod niagara_data_channel_islands;
#[path = "NiagaraDataChannelManager.rs"]
pub mod niagara_data_channel_manager;
#[path = "NiagaraDataChannel_Map.rs"]
pub mod niagara_data_channel_map;
#[path = "../Public/NiagaraDataChannelPublishRequest.rs"]
pub mod niagara_data_channel_publish_request;
#[path = "DataInterface/NiagaraDataInterfaceDataChannelRead.rs"]
pub mod niagara_data_channel_read;
#[path = "../Public/NiagaraDataChannelVariable.rs"]
pub mod niagara_data_channel_variable;
#[path = "DataInterface/NiagaraDataInterfaceDataChannelWrite.rs"]
pub mod niagara_data_channel_write;
#[path = "NiagaraDataInterface.rs"]
pub mod niagara_data_interface;
#[path = "NiagaraDataInterface2DArrayTexture.rs"]
pub mod niagara_data_interface_2d_array_texture;
#[path = "DataInterface/NiagaraDataInterfaceActorComponent.rs"]
pub mod niagara_data_interface_actor_component;
#[path = "NiagaraDataInterfaceArray.rs"]
pub mod niagara_data_interface_array;
#[path = "DataInterface/NiagaraDataInterfaceArrayDistributionInt.rs"]
pub mod niagara_data_interface_array_distribution_int;
#[path = "NiagaraDataInterfaceArrayFunctionLibrary.rs"]
pub mod niagara_data_interface_array_function_library;
#[path = "NiagaraDataInterfaceArrayImpl.rs"]
pub mod niagara_data_interface_array_impl;
#[path = "DataInterface/NiagaraDataInterfaceArraySpawnBurst.rs"]
pub mod niagara_data_interface_array_spawn_burst;
#[path = "DataInterface/NiagaraDataInterfaceAsyncGpuTrace.rs"]
pub mod niagara_data_interface_async_gpu_trace;
#[path = "NiagaraDataInterfaceCamera.rs"]
pub mod niagara_data_interface_camera;
#[path = "../Classes/NiagaraDataInterfaceCollisionQuery.rs"]
pub mod niagara_data_interface_collision_query;
#[path = "DataInterface/NiagaraDataInterfaceConsoleVariable.rs"]
pub mod niagara_data_interface_console_variable;
#[path = "NiagaraDataInterfaceCubeTexture.rs"]
pub mod niagara_data_interface_cube_texture;
#[path = "../Classes/NiagaraDataInterfaceCurveBase.rs"]
pub mod niagara_data_interface_curve_base;
#[path = "DataInterface/NiagaraDataInterfaceDataChannelCommon.rs"]
pub mod niagara_data_interface_data_channel_common;
#[path = "NiagaraDataInterfaceExport.rs"]
pub mod niagara_data_interface_export;
#[path = "DataInterface/NiagaraDataInterfaceGBuffer.rs"]
pub mod niagara_data_interface_gbuffer;
#[path = "NiagaraDataInterfaceGrid3DCollectionReader.rs"]
pub mod niagara_data_interface_grid3d_collection_reader;
#[path = "NiagaraDataInterfaceGrid3DCollectionUtils.rs"]
pub mod niagara_data_interface_grid3d_collection_utils;
#[path = "NiagaraDataInterfaceIntRenderTarget2D.rs"]
pub mod niagara_data_interface_int_render_target_2d;
#[path = "NiagaraDataInterfaceMeshRendererInfo.rs"]
pub mod niagara_data_interface_mesh_renderer_info;
#[path = "NiagaraDataInterfaceOcclusion.rs"]
pub mod niagara_data_interface_occlusion;
#[path = "DataInterface/NiagaraDataInterfacePropertyInterface.rs"]
pub mod niagara_data_interface_property_interface;
#[path = "../Classes/NiagaraDataInterfaceRenderTarget2D.rs"]
pub mod niagara_data_interface_render_target_2d;
#[path = "NiagaraDataInterfaceRenderTarget2DArray.rs"]
pub mod niagara_data_interface_render_target_2d_array;
#[path = "NiagaraDataInterfaceRenderTargetCube.rs"]
pub mod niagara_data_interface_render_target_cube;
#[path = "DataInterface/NiagaraDataInterfaceRibbon.rs"]
pub mod niagara_data_interface_ribbon;
#[path = "NiagaraDataInterfaceRW.rs"]
pub mod niagara_data_interface_rw;
#[path = "DataInterface/NiagaraDataInterfaceSimCacheReader.rs"]
pub mod niagara_data_interface_sim_cache_reader;
#[path = "NiagaraDataInterfaceSkeletalMeshConnectivity.rs"]
pub mod niagara_data_interface_skeletal_mesh_connectivity;
#[path = "NiagaraDataInterfaceSparseVolumeTexture.rs"]
pub mod niagara_data_interface_sparse_volume_texture;
#[path = "../Classes/NiagaraDataInterfaceSpline.rs"]
pub mod niagara_data_interface_spline;
#[path = "NiagaraDataInterfaceSpriteRendererInfo.rs"]
pub mod niagara_data_interface_sprite_renderer_info;
#[path = "DataInterface/NiagaraDataInterfaceStaticMeshIndirect.rs"]
pub mod niagara_data_interface_static_mesh_indirect;
#[path = "../Classes/NiagaraDataInterfaceTexture.rs"]
pub mod niagara_data_interface_texture;
#[path = "DataInterface/NiagaraDataInterfaceUtilities.rs"]
pub mod niagara_data_interface_utilities;
#[path = "../Classes/NiagaraDataInterfaceVector2DCurve.rs"]
pub mod niagara_data_interface_vector2d_curve;
#[path = "../Classes/NiagaraDataInterfaceVector4Curve.rs"]
pub mod niagara_data_interface_vector4_curve;
#[path = "../Classes/NiagaraDataInterfaceVectorCurve.rs"]
pub mod niagara_data_interface_vector_curve;
#[path = "NiagaraDataInterfaceVectorField.rs"]
pub mod niagara_data_interface_vector_field;
#[path = "DataInterface/NiagaraDataInterfaceVirtualTexture.rs"]
pub mod niagara_data_interface_virtual_texture;
#[path = "NiagaraDataInterfaceVirtualTextureSample.rs"]
pub mod niagara_data_interface_virtual_texture_sample;
#[path = "NiagaraDataInterfaceVolumeCache.rs"]
pub mod niagara_data_interface_volume_cache;
#[path = "NiagaraDataInterfaceVolumeTexture.rs"]
pub mod niagara_data_interface_volume_texture;
#[path = "NiagaraDataManager.rs"]
pub mod niagara_data_manager;
#[path = "NiagaraDataSetReadback.rs"]
pub mod niagara_data_set_readback;
#[path = "DataInterface/NiagaraDataInterfaceDataTable.rs"]
pub mod niagara_data_table;
#[path = "DataInterface/NiagaraDataInterfaceDebugDraw.rs"]
pub mod niagara_debug_draw;
#[path = "NiagaraDebuggerClient.rs"]
pub mod niagara_debugger_client;
#[path = "NiagaraDecalRendererProperties.rs"]
pub mod niagara_decal_renderer_properties;
#[path = "../Public/NiagaraDefines.rs"]
pub mod niagara_defines;
#[path = "DataInterface/NiagaraDataInterfaceDynamicMesh.rs"]
pub mod niagara_dynamic_mesh;
#[path = "../Classes/NiagaraEffectType.rs"]
pub mod niagara_effect_type;
#[path = "NiagaraEmitterHandle.rs"]
pub mod niagara_emitter_handle;
#[path = "NiagaraEmptyUAVPool.rs"]
pub mod niagara_empty_uav_pool;
#[path = "../Classes/NiagaraEvents.rs"]
pub mod niagara_events;
#[path = "NiagaraFunctionLibrary.rs"]
pub mod niagara_function_library;
#[path = "NiagaraGeneratedDataAudioSampling.rs"]
pub mod niagara_generated_data_audio_sampling;
#[path = "NiagaraGpuComputeDebug.rs"]
pub mod niagara_gpu_compute_debug;
#[path = "NiagaraGpuComputeDispatch.rs"]
pub mod niagara_gpu_compute_dispatch;
#[path = "NiagaraGPUInstanceCountManager.rs"]
pub mod niagara_gpu_instance_count_manager;
#[path = "NiagaraGpuReadbackManager.rs"]
pub mod niagara_gpu_readback_manager;
#[path = "NiagaraGPUSystemTick.rs"]
pub mod niagara_gpu_system_tick;
#[path = "NiagaraDataInterfaceLandscape.rs"]
pub mod niagara_landscape;
#[path = "NiagaraLightRendererProperties.rs"]
pub mod niagara_light_renderer_properties;
#[path = "DataInterface/NiagaraDataInterfaceMemoryBuffer.rs"]
pub mod niagara_memory_buffer;
#[path = "../Public/NiagaraMessageStore.rs"]
pub mod niagara_message_store;
#[path = "NiagaraModule.rs"]
pub mod niagara_module;
#[path = "NiagaraDataInterfaceNeighborQuery.rs"]
pub mod niagara_neighbor_query;
#[path = "NiagaraParameterBinding.rs"]
pub mod niagara_parameter_binding;
#[path = "NiagaraParameterCollection.rs"]
pub mod niagara_parameter_collection;
#[path = "NiagaraParameterDefinitionsSubscriber.rs"]
pub mod niagara_parameter_definitions_subscriber;
#[path = "NiagaraDataInterfaceParticleRead.rs"]
pub mod niagara_particle_read;
#[path = "NiagaraPerfBaseline.rs"]
pub mod niagara_perf_baseline;
#[path = "DataInterface/NiagaraDataInterfacePhysicsAsset.rs"]
pub mod niagara_physics_asset;
#[path = "NiagaraPlatformSet.rs"]
pub mod niagara_platform_set;
#[path = "NiagaraPreviewGrid.rs"]
pub mod niagara_preview_grid;
#[path = "NiagaraDataInterfaceRasterizationGrid3D.rs"]
pub mod niagara_rasterization_grid3d;
#[path = "NiagaraDataInterfaceRenderTargetVolume.rs"]
pub mod niagara_render_target_volume;
#[path = "NiagaraRendererComponents.rs"]
pub mod niagara_renderer_components;
#[path = "NiagaraRendererDecals.rs"]
pub mod niagara_renderer_decals;
#[path = "NiagaraRendererLights.rs"]
pub mod niagara_renderer_lights;
#[path = "NiagaraRendererMaterialParameters.rs"]
pub mod niagara_renderer_material_parameters;
#[path = "NiagaraRendererReadback.rs"]
pub mod niagara_renderer_readback;
#[path = "NiagaraRendererVolumes.rs"]
pub mod niagara_renderer_volumes;
#[path = "NiagaraResolveDIHelpers.rs"]
pub mod niagara_resolve_di_helpers;
#[path = "NiagaraDataInterfaceRigidMeshCollisionQuery.rs"]
pub mod niagara_rigid_mesh_collision;
#[path = "NiagaraScalabilityManager.rs"]
pub mod niagara_scalability_manager;
#[path = "DataInterface/NiagaraDataInterfaceSceneCapture2D.rs"]
pub mod niagara_scene_capture_2d;
#[path = "NiagaraSceneProxy.rs"]
pub mod niagara_scene_proxy;
#[path = "NiagaraScript.rs"]
pub mod niagara_script;
#[path = "NiagaraScriptExecutionParameterStore.rs"]
pub mod niagara_script_execution_parameter_store;
#[path = "../Public/NiagaraScriptRuntimeCookedData.rs"]
pub mod niagara_script_runtime_cooked_data;
#[path = "NiagaraSimCache.rs"]
pub mod niagara_sim_cache;
#[path = "NiagaraSimCacheCompare.rs"]
pub mod niagara_sim_cache_compare;
#[path = "NiagaraSimCacheJson.rs"]
pub mod niagara_sim_cache_json;
#[path = "DataInterface/NiagaraDataInterfaceSocketReader.rs"]
pub mod niagara_socket_reader;
#[path = "../Public/NiagaraSoloReasonEnum.rs"]
pub mod niagara_solo_reason_enum;
#[path = "Stateless/NiagaraStatelessCommon.rs"]
pub mod niagara_stateless_common;
#[path = "Stateless/NiagaraStatelessComputeManager.rs"]
pub mod niagara_stateless_compute_manager;
#[path = "Stateless/NiagaraStatelessDrawDebugContext.rs"]
pub mod niagara_stateless_draw_debug_context;
#[path = "Stateless/NiagaraStatelessEmitterDataBuildContext.rs"]
pub mod niagara_stateless_emitter_data_build_context;
#[path = "Stateless/NiagaraStatelessEmitterInstance.rs"]
pub mod niagara_stateless_emitter_instance;
#[path = "Stateless/NiagaraStatelessEmitterTemplate.rs"]
pub mod niagara_stateless_emitter_template;
#[path = "Stateless/Expressions/NiagaraStatelessExpressionColor.rs"]
pub mod niagara_stateless_expression_color;
#[path = "Stateless/Expressions/NiagaraStatelessExpressionFloat.rs"]
pub mod niagara_stateless_expression_float;
#[path = "Stateless/Expressions/NiagaraStatelessExpressionVec2.rs"]
pub mod niagara_stateless_expression_vec2;
#[path = "Stateless/Expressions/NiagaraStatelessExpressionVec3.rs"]
pub mod niagara_stateless_expression_vec3;
#[path = "Stateless/Expressions/NiagaraStatelessExpressionVec4.rs"]
pub mod niagara_stateless_expression_vec4;
#[path = "Stateless/Modules/NiagaraStatelessModule_AddVelocity.rs"]
pub mod niagara_stateless_module_add_velocity;
#[path = "Stateless/Modules/NiagaraStatelessModule_DecalAttributes.rs"]
pub mod niagara_stateless_module_decal_attributes;
#[path = "Stateless/Modules/NiagaraStatelessModule_DynamicMaterialParameters.rs"]
pub mod niagara_stateless_module_dynamic_material_parameters;
#[path = "Stateless/Modules/NiagaraStatelessModule_InitialMeshOrientation.rs"]
pub mod niagara_stateless_module_initial_mesh_orientation;
#[path = "Stateless/Modules/NiagaraStatelessModule_InitializeParticle.rs"]
pub mod niagara_stateless_module_initialize_particle;
#[path = "Stateless/Modules/NiagaraStatelessModule_LightAttributes.rs"]
pub mod niagara_stateless_module_light_attributes;
#[path = "Stateless/Modules/NiagaraStatelessModule_MeshIndex.rs"]
pub mod niagara_stateless_module_mesh_index;
#[path = "Stateless/Modules/NiagaraStatelessModule_RotateAroundPoint.rs"]
pub mod niagara_stateless_module_rotate_around_point;
#[path = "Stateless/Modules/NiagaraStatelessModule_ScaleMeshSizeBySpeed.rs"]
pub mod niagara_stateless_module_scale_mesh_size_by_speed;
#[path = "Stateless/Modules/NiagaraStatelessModule_ScaleSpriteSizeBySpeed.rs"]
pub mod niagara_stateless_module_scale_sprite_size_by_speed;
#[path = "Stateless/Modules/NiagaraStatelessModule_ShapeLocation.rs"]
pub mod niagara_stateless_module_shape_location;
#[path = "Stateless/Modules/NiagaraStatelessModule_SolveVelocitiesAndForces.rs"]
pub mod niagara_stateless_module_solve_velocities_and_forces;
#[path = "Stateless/Modules/NiagaraStatelessModule_SubUVAnimation.rs"]
pub mod niagara_stateless_module_sub_uv_animation;
#[path = "Stateless/NiagaraStatelessNoiseLUT.rs"]
pub mod niagara_stateless_noise_lut;
#[path = "NiagaraSystemInstanceController.rs"]
pub mod niagara_system_instance_controller;
#[path = "NiagaraSystemMemReport.rs"]
pub mod niagara_system_mem_report;
#[path = "NiagaraSystemRenderData.rs"]
pub mod niagara_system_render_data;
#[path = "NiagaraSystemSimulation.rs"]
pub mod niagara_system_simulation;
#[path = "NiagaraSystemStaticBuffers.rs"]
pub mod niagara_system_static_buffers;
#[path = "NiagaraTrace.rs"]
pub mod niagara_trace;
#[path = "NiagaraTypeRegistry.rs"]
pub mod niagara_type_registry;
#[path = "NiagaraTypes.rs"]
pub mod niagara_types;
#[path = "DataInterface/NiagaraDataInterfaceUObjectPropertyReader.rs"]
pub mod niagara_uobject_property_reader;
#[path = "../Classes/NiagaraValidationRule.rs"]
pub mod niagara_validation_rule;
#[path = "NiagaraVolumeRendererProperties.rs"]
pub mod niagara_volume_renderer_properties;
#[path = "NiagaraWorldManager.rs"]
pub mod niagara_world_manager;
#[path = "NiagaraRenderer.rs"]
pub mod renderer;
#[path = "NiagaraRendererProperties.rs"]
pub mod renderer_properties;
#[path = "NiagaraResourceArrayWriter.rs"]
pub mod resource_array_writer;
#[path = "NiagaraRibbonRendererProperties.rs"]
pub mod ribbon_props;
#[path = "NiagaraScriptExecutionContext.rs"]
pub mod script_execution;
#[path = "DataInterface/NiagaraDataInterfaceSimpleCounter.rs"]
pub mod simple_counter;
#[path = "NiagaraSimplexNoise.rs"]
pub mod simplex_noise;
#[path = "NiagaraSimulationStageBase.rs"]
pub mod simulation_stage_base;
#[path = "../Public/NiagaraSimulationStageCompileData.rs"]
pub mod simulation_stage_compile_data;
#[path = "NiagaraDataInterfaceSkeletalMesh.rs"]
pub mod skeletal_mesh;
#[path = "NiagaraSpriteRendererProperties.rs"]
pub mod sprite_props;
#[path = "Stateless/NiagaraStatelessEmitter.rs"]
mod stateless;
#[path = "DataInterface/NiagaraDataInterfaceStaticMesh.rs"]
pub mod static_mesh;
#[path = "DataInterface/NiagaraDataInterfaceSystemProperties.rs"]
pub mod system_properties;
#[path = "../Public/NiagaraTickBehaviorEnum.rs"]
pub mod tick_behavior;
#[path = "../../../../../../Source/Runtime/VectorVM/Private/VectorVM.rs"]
pub mod vector_vm;
#[path = "VolumeCache.rs"]
pub mod volume_cache;
pub use stateless::{FParticle, UNiagaraStatelessEmitter};
#[path = "NiagaraRendererMeshes.rs"]
pub mod meshes;
#[path = "NiagaraRendererRibbons.rs"]
pub mod ribbons;
#[path = "NiagaraRendererSprites.rs"]
pub mod sprites;
pub use ribbons::{FRibbonBatches, FRibbonPoint};
pub use sprites::FNiagaraRendererSprites;
#[path = "NiagaraParameterStore.rs"]
mod parameters;
pub use meshes::FNiagaraRendererMeshes;
#[path = "NiagaraSystemInstance.rs"]
mod instance;
pub use emitter::{FMeshRenderer, FVersionedNiagaraEmitterData};
pub use instance::{FMeshParticle, FNiagaraSystemInstance};

#[path = "NiagaraEmitterInstanceImpl.rs"]
mod burst;
#[path = "NiagaraDataInterfaceCurve.rs"]
pub mod curve;
#[path = "NiagaraEmitterInstance.rs"]
mod events;

pub struct UNiagaraSystem {
    bindings: events::FEmitterBindings,
    pub stateless: Vec<UNiagaraStatelessEmitter>,
    pub emitters: Vec<FVersionedNiagaraEmitterData>,
    pub effect_type: Option<niagara_effect_type::UNiagaraEffectType>,
    pub scalability_platform_set: niagara_platform_set::FNiagaraPlatformSet,
    pub parameter_collections: Vec<niagara_parameter_collection::UNiagaraParameterCollection>,
    pub light_renderers: Vec<niagara_light_renderer_properties::UNiagaraLightRendererProperties>,
    pub sprite_renderers: Vec<sprite_props::UNiagaraSpriteRendererProperties>,
    pub ribbon_renderers: Vec<ribbon_props::UNiagaraRibbonRendererProperties>,
    pub mesh_renderers: Vec<mesh_props::UNiagaraMeshRendererProperties>,
    pub collision_queries:
        Vec<niagara_data_interface_collision_query::UNiagaraDataInterfaceCollisionQuery>,
    pub texture_interfaces: Vec<niagara_data_interface_texture::UNiagaraDataInterfaceTexture>,
    pub render_target_2d_interfaces:
        Vec<niagara_data_interface_render_target_2d::UNiagaraDataInterfaceRenderTarget2D>,
    pub max_pool_size: u32,
    pub pool_prime_size: u32,
    pub sim_cache: Option<niagara_sim_cache::UNiagaraSimCache>,
    pub data_channels: Vec<niagara_data_channel::UNiagaraDataChannel>,
    pub decal_renderers: Vec<niagara_decal_renderer_properties::UNiagaraDecalRendererProperties>,
}

impl Default for UNiagaraSystem {
    /// Construct an empty Niagara system definition.
    fn default() -> Self {
        Self {
            bindings: events::FEmitterBindings::default(),
            stateless: Vec::new(),
            emitters: Vec::new(),
            effect_type: None,
            scalability_platform_set: niagara_platform_set::FNiagaraPlatformSet::default(),
            parameter_collections: Vec::new(),
            light_renderers: Vec::new(),
            sprite_renderers: Vec::new(),
            ribbon_renderers: Vec::new(),
            mesh_renderers: Vec::new(),
            collision_queries: Vec::new(),
            texture_interfaces: Vec::new(),
            render_target_2d_interfaces: Vec::new(),
            max_pool_size: 32,
            pool_prime_size: 0,
            sim_cache: None,
            data_channels: Vec::new(),
            decal_renderers: Vec::new(),
        }
    }
}

impl UNiagaraSystem {
    /// Construct an empty programmable Niagara system asset.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Return whether this system is allowed to run under current Niagara scalability.
    pub fn is_allowed_by_scalability(&self) -> bool {
        self.scalability_platform_set.is_active()
    }
}

/// Resolve a mandatory serialized field.
fn field<'f, 'a>(fields: &'f [Tag<'a>], key: &str) -> Result<&'f Tag<'a>, String> {
    fields
        .iter()
        .find(|t| t.name == key)
        .ok_or_else(|| format!("Missing Niagara field {key}"))
}

/// Decode one nested struct using the package's property tag version.
fn nested<'a>(pkg: &FPackage, fields: &[Tag<'a>], key: &str) -> Result<Vec<Tag<'a>>, String> {
    let t = field(fields, key).map_err(|e| format!("Struct: {e}"))?;
    Tag::fields(&mut FArchive::new(t.data), &pkg.names, pkg.summary.ue5)
        .map_err(|e| format!("Struct {key}: {e}"))
}

/// Decode a typed array of tagged editor structs.
fn rows<'a>(
    pkg: &FPackage,
    fields: &[Tag<'a>],
    key: &str,
    ty: &str,
) -> Result<Vec<Vec<Tag<'a>>>, String> {
    field(fields, key)
        .map_err(|e| format!("Array: {e}"))?
        .structures(&pkg.names, pkg.summary.ue5, ty)
        .map_err(|e| format!("Array {key}: {e}"))
}

/// Read a reflected object reference.
fn reference(fields: &[Tag<'_>], key: &str) -> Result<i32, String> {
    field(fields, key)
        .map_err(|e| format!("Reference: {e}"))?
        .object_index()
        .map_err(|e| format!("Reference {key}: {e}"))
}

/// Read a package-scoped name including its serialized instance suffix.
fn name(pkg: &FPackage, fields: &[Tag<'_>], key: &str) -> Result<String, String> {
    let t = field(fields, key).map_err(|e| format!("Name: {e}"))?;
    pkg.names
        .resolve(&mut FArchive::new(t.data))
        .map_err(|e| format!("Name {key}: {e}"))
}

/// Read the four words of a Niagara asset version identifier.
fn guid(fields: &[Tag<'_>], key: &str) -> Result<[u32; 4], String> {
    let t = field(fields, key).map_err(|e| format!("Version: {e}"))?;
    FArchive::new(t.data)
        .guid()
        .map_err(|e| format!("Version {key}: {e}"))
}

struct FSystemAsset<'a> {
    bytes: &'a [u8],
    package: FPackage,
}

impl<'a> FSystemAsset<'a> {
    /// Follow a positive object index after checking its native class.
    fn export(&self, id: i32, ty: &str) -> Result<Vec<Tag<'a>>, String> {
        let row = usize::try_from(id)
            .ok()
            .and_then(|v| v.checked_sub(1))
            .and_then(|i| self.package.exports.get(i))
            .ok_or_else(|| format!("Invalid {ty} export {id}"))?;
        let class = self
            .package
            .object(row.class)
            .map_err(|e| format!("Export {id} class: {e}"))?;
        if class != ty {
            return Err(format!("Expected {ty}, got {class}"));
        }
        Tag::read(self.bytes, &self.package, row).map_err(|e| format!("{ty} {}: {e}", row.name))
    }
}

impl UNiagaraSystem {
    /// Load enabled standard emitter instances from an uncooked UE package.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Niagara package: {e}"))?;
        let asset = FSystemAsset { bytes, package };
        let pkg = &asset.package;
        let i = pkg
            .exports
            .iter()
            .position(|e| e.asset && pkg.object(e.class) == Ok("NiagaraSystem"))
            .ok_or("No Niagara system asset")?;
        let fields = asset
            .export(
                i32::try_from(i + 1).map_err(|e| format!("Asset index: {e}"))?,
                "NiagaraSystem",
            )
            .map_err(|e| format!("Load system: {e}"))?;
        let mut bindings = events::FEmitterBindings::default();
        let mut emitters = Vec::new();
        let mut stateless = Vec::new();
        for h in rows(pkg, &fields, "EmitterHandles", "NiagaraEmitterHandle")
            .map_err(|e| format!("System handles: {e}"))?
        {
            if field(&h, "bIsEnabled")
                .map_err(|e| format!("Emitter state: {e}"))?
                .flags
                & 16
                == 0
            {
                continue;
            }
            let mode = name(pkg, &h, "EmitterMode").map_err(|e| format!("Emitter mode: {e}"))?;
            if mode.ends_with("::Stateless") {
                stateless.push(
                    asset
                        .stateless(&h)
                        .map_err(|e| format!("Lightweight emitter: {e}"))?,
                );
                continue;
            }
            if !mode.ends_with("::Standard") {
                return Err(format!("Unsupported mode {mode}"));
            }
            let label = name(pkg, &h, "Name").map_err(|e| format!("Emitter label: {e}"))?;
            let v = asset
                .version(&h)
                .map_err(|e| format!("Emitter version {label}: {e}"))?;
            let target =
                name(pkg, &v, "SimTarget").map_err(|e| format!("Simulation target: {e}"))?;
            if !target.ends_with("::CPUSim") {
                return Err(format!("Unsupported target {target}"));
            }
            if asset
                .bind_particle_renderer(&h, &v, &label, &mut bindings)
                .map_err(|e| format!("Emitter {label}: {e}"))?
            {
                continue;
            }
            emitters.push(
                asset
                    .emitter(&v, &label)
                    .map_err(|e| format!("Emitter {label}: {e}"))?,
            );
        }
        bindings
            .validate()
            .map_err(|e| format!("Event links: {e}"))?;
        Ok(Self {
            bindings,
            emitters,
            stateless,
            effect_type: None,
            scalability_platform_set: niagara_platform_set::FNiagaraPlatformSet::default(),
            parameter_collections: Vec::new(),
            light_renderers: Vec::new(),
            sprite_renderers: Vec::new(),
            ribbon_renderers: Vec::new(),
            mesh_renderers: Vec::new(),
            collision_queries: Vec::new(),
            texture_interfaces: Vec::new(),
            render_target_2d_interfaces: Vec::new(),
            max_pool_size: 32,
            pool_prime_size: 0,
            sim_cache: None,
            data_channels: Vec::new(),
            decal_renderers: Vec::new(),
        })
    }
}
