# UE-Rust

A Rust rewrite of **Unreal Engine 6 (latest `ue6-main` development branch)** targeting 1:1 structural and naming parity, full subsystem fidelity — including **Lumen**, **Nanite**, **MegaLights**, and **Verse** — Rust-native build tooling (`ubt`), a 1:1 UE-style Slate editor, and direct execution of unmodified non-C++ Unreal Engine sample projects.

For architecture rules, build/test/launch workflows, coding standards, and contribution guidelines, see [AGENTS.md](AGENTS.md). Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).

## Run

Requires Windows x64 (D3D12), Rust, and the Windows SDK:

```bash
cargo ubt launch editor
```

| Category | Module | Progress | Summary |
| --- | --- | :---: | --- |
| Build & Project Infrastructure | `UnrealBuildTool` (`ubt`) | 5.6% | Timed Release verification, linker detection, `test --performance`, editor/runtime launch, Blueprint `--invoke`, visual diff and inspection |
| | `Projects` (`.uproject` / `.uplugin`) | 8.0% | `.uproject` and template project parsing implemented; `.uplugin` and plugin graph pending |
| | `ConfigCacheIni` (`.ini`) | 4.5% | INI hierarchy, editor startup, runtime default map and per-project editor settings persistence |
| | UAT / Cook / Pak / IoStore / Zen | 0.6% | `Developer/Zen` (`ZenServerInterface`) off-thread local Zen service & data directory verification; UAT/Cook/Pak/IoStore pending |
| Core Runtime & Native Assets | `Core` | 1.4% | Math, `BasicMathExpressionEvaluator`, `SHMath`, `CompactBinary`, archives, compressed buffers, OS culture, `FText` history formatting (`FastDecimalFormat`) and `.locres` tables |
| | `CoreUObject` | 2.6% | Package tables, `PackageName`, legacy zlib `BulkData`/`EditorBulkData`, `UFunction`/`FField` exports, Kismet VM (`Script`/`ScriptCore`/`ScriptArray`/`PropertyStruct`) and property tags |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | Isolated UClass and UStruct derives with safe typed property accessors |
| | `AssetRegistry` | 3.6% | Header-only loose `.uasset`/`.umap` package scanning indexing all 3,871 `Content Examples` packages (71 maps) with zero rejections; `AssetRegistry.bin` & dependency graph pending |
| | `ImageCore` / `ImageWrapper` | 5.6% | `Runtime/ImageCore` (`ImageCoreDelta` UE delta decoding) + embedded PNG/JPEG thumbnail decoding; BCn/ASTC/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 5.2% | Borderless resizable Win32 window, `WindowsMessageInputDevice` raw mouse packets (`WM_INPUT`), DPI, double-click, capture, UTF-16 input and Unicode clipboard |
| | `InputCore` / `EnhancedInput` | 5.2% | `Runtime/InputCore` (`WindowsPlatformInput`), `Plugins/EnhancedInput` (contexts, triggers, modifiers) & classic `InputComponent`/`InputDelegateBinding`/`InputSettings`/`PlayerInput` binding persistent Blueprint & widget graphs |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 6.2% | `D3D12UniformBuffer` dynamic material constants, `D3D12ShadowDepth` cached point/spot/CSM shadows, `D3D12LumenScreenProbeGather`, `D3D12LumenReflections`, VRAM-resident `D3D12VertexBuffer`, `D3D12HZB`, MRT `BasePass` GBuffer & deferred lighting, `RHICommandList`, `D3D12UploadHeap`, `D3D12ShaderResourceView` and `D3D12Query` |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 2.3% | `MaterialShader` & `HLSLMaterialTranslator` compiling native world-space/tangent-normal material graphs to DXC GBuffer shaders, plus in-memory includes & `ShaderMinifier` for mounted UE 6 shaders & BLAKE3 cache |
| | `RenderCore` | 0.8% | Permutation-keyed global shader map (`FGlobalShader`), external ClearPS/UAV clears, fullscreen vertex factory and root parameters; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 7.6% | Hardware `ShadowSetup` (cached masked point/spot shadow maps & texel-stabilized directional CSM), `D3D12UniformBuffer` live Blueprint `MaterialInstanceDynamic` updates, MRT `BasePassRendering` + `LightRendering`, VRAM `MeshDrawCommands`, `HZB`, `TextureStreamingManager` and ACES |
| | Static/Skeletal Render Geometry & Textures | 3.4% | `MeshDescriptionLegacy` & `StaticMeshSourceData`, `TextRenderComponent`/`Motion` & `Font` dynamic world text, `InstancedStaticMesh`, `Runtime/RawMesh` (2M+ tri `Content Examples` maps), multi-material `StaticMeshRender`, `SkeletalMeshLODModel`, `SkinnedMeshCPUSkinning`, `ImageCoreDelta` & Kraken/zlib decoding |
| | Material Graph & Material Compilation | 5.0% | `MaterialAttributeDefinitions` layered material attributes & normal blending, live `MaterialInstanceDynamic` GPU constant buffers, `MaterialVertexShader` WPO, `MaterialInterface`, `MaterialCompiler/Registers`, `HLSLMaterialTranslator` & `MaterialShader` |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 1.4% | Stabilized directional CSM + cached point/spot shadow maps, `SkyAtmosphere` single scattering, `ExponentialHeightFog`, `SkyLight` SH capture and ACES filmic tone mapping; VSM and TSR pending |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 4.0% | Temporal screen-probe reprojection (69% reuse, 5.94 ms GPU median) & adaptive thin-surface probes (`LumenScreenProbeGather`/`Placement`/`Temporal`), `LumenFinalGatherQuality`, D32 `LumenReflectionTracing` (`D3D12LumenReflections`) & CSM-shadowed GI |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` + `UMG` | 13.0% | Dedicated `Runtime/UMG` (`UserWidget`, `WidgetBlueprintGeneratedClass`, `CanvasPanel`, `Image`, `TextBlock`, `MaterialUI`) & `SConstraintCanvas` live in PIE/game viewports, plus `SlateRHIResourceManager`, `SMenuBuilder`, `SOutputLogView`, `SWidgetDrawer`, `FCompositeFont` and `FAppStyle` SVGs |
| | `LevelEditor` + `UnrealEd` | 11.9% | Full `SHomeScreen` sidebar/project creation/startup prefs, searchable `LevelEditorMenu`, `SActorDetails`, Play In Editor (`PlayLevel`), `EditorActorFolders`, 1/2/3/4-pane viewports and Undo/Redo |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 13.8% | `SDetailsViewBase` section pills/transform channels/reset arrows & `SPropertyEditorAsset` thumbnails, full Content Drawer source groups/toolbar/import, dockable Output Log and Outliner folders |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 2.9% | `Persona`, `SkeletonEditor` & `EditorWidgets` (`STransportControl`, `SAnimNotifyPanel`, `AnimBlueprintPreview`, D3D12 `SkeletalMeshPreview`, `SBlendSpaceGridWidget`), D3D12 `STextureEditorViewport` & material previews |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 1.6% | Persistent `Level` embedded actor/mesh loading & native World Partition actors, `PostProcessVolume` blending, `DirectionalLight`, `PointLight`/`SpotLight`, `SkyAtmosphere`, `ExponentialHeightFog` and `SkyLight` |
| | `Launch` (UnrealGame) | 2.0% | `LaunchEngineLoop` spawns possessed `Character` at `PlayerStart`, drives Blueprint + `EnhancedInput` + `AnimInstance`, resolves bone cameras and renders frustum-culled textured first-person meshes |
| | **Blueprint VM / Kismet** | 7.6% | Executes `Content Examples` Blueprints (`BlueprintGeneratedClass`, `ActorScript`, `ActorLifecycle`, `ActorTick`, `ActorInput`), `PrimitiveComponentOverlap` (`BoxComponent`/`ShapeComponent`), looping `Timeline`/`CurveFloat`, `TimerManager`, latent delays, inherited interfaces, dynamic world text & `MaterialInstanceDynamic` GPU updates |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 5.8% | Live PIE (`PlayLevel`), `PlayerController`, `PlayerCameraManager` + `CameraStackTypes` blends, `LevelActor` spawn collision resolution, `SpringArmComponent`, `AIModule`/`NavigationSystem` & live UMG HUDs across First-Person, Third-Person, Top-Down & `Content Examples` |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 1.8% | `Experimental/Chaos` (`GJK` capsule sweep, `MTD` penetration, `ConvexBuilder`, `TriangleMeshRaycast` BVH), `CollisionProfile`, `SceneQuery`, `StaticMeshCollision`, `BodyInstance`/`BodySetup`, `BoxElem` and `ConvexElem`; rigid-body dynamics pending |
| | Animation / `SkeletalMesh` / `ControlRig` | 9.8% | `Plugins/Runtime/RigVM` (bytecode, branches, dispatch), `Plugins/Animation/ControlRig` (`AnimNode_ControlRig`, foot traces) & `Plugins/Experimental/FullBodyIK/PBIK` live on possessed character poses, plus `AnimInstance`/`ExposedValueHandler` state machines, `BlendSpace`/`AimOffset` & `AnimSync` |
| | Niagara & Cascade (VFX) | 3.2% | `Plugins/FX/Niagara` (`NiagaraSystem`/`Emitter`/`Stateless`, `NiagaraRendererMeshes`/`Sprites`) & Cascade `FXSystem` (`ParticleSystem`, `ParticleModules`, `ParticleEmitterInstances`, `ParticleMeshEmitterInstance`, `Distribution`, `ParticleRendering`) feeding translucent mesh bursts & particle lights into deferred rendering |
| | Audio / MetaSounds | 2.1% | `Runtime/Windows/AudioMixerXAudio2` buffered hardware output, `Runtime/AudioMixer`, `Runtime/SignalProcessing`, `SoundWave` decoding, `SoundCue`/`SoundNode`/`SoundNodeWavePlayer` graphs & `EditorAudio` Content Browser/PIE playback; MetaSounds pending |
| **Total** | **UE-Rust Overall** | **~2.68%** | **100k+ LOC milestone**: 436 engine source files / 101,778 lines across Rust and HLSL, executing 4 `Content Examples` maps (Welcome, `Material_Instances`, `Blueprint_Communication`, `Blueprint_Overview` 2.21M tris) with layered material attributes, Cascade & **Niagara** VFX, `Runtime/UMG`, Chaos profiles, hardware MRT Deferred Lighting/Shadows, temporal/adaptive **Lumen**, XAudio2 & `RigVM`/`ControlRig`/`PBIK` |
