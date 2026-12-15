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
| Build & Project Infrastructure | `UnrealBuildTool` (`ubt`) | 6.4% | Timed Release verification, linker detection, `test --performance`, `dump-diff` (`DumpDiff`/`DumpParameters`/`DumpRegions` pass-by-pass UE 6 `DumpGPU` comparison), editor/runtime launch, Blueprint `--invoke`, visual diff and inspection |
| | `Projects` (`.uproject` / `.uplugin`) | 8.0% | `.uproject` and template project parsing implemented; `.uplugin` and plugin graph pending |
| | `ConfigCacheIni` (`.ini`) | 4.5% | INI hierarchy, editor startup, runtime default map and per-project editor settings persistence |
| | UAT / Cook / Pak / IoStore / Zen | 0.6% | `Developer/Zen` (`ZenServerInterface`) off-thread local Zen service & data directory verification; UAT/Cook/Pak/IoStore pending |
| Core Runtime & Native Assets | `Core` | 1.4% | Math, `BasicMathExpressionEvaluator`, `SHMath`, `CompactBinary`, archives, compressed buffers, OS culture, `FText` history formatting (`FastDecimalFormat`) and `.locres` tables |
| | `CoreUObject` | 2.6% | Package tables, `PackageName`, legacy zlib `BulkData`/`EditorBulkData`, `UFunction`/`FField` exports, Kismet VM (`Script`/`ScriptCore`/`ScriptArray`/`PropertyStruct`) and property tags |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | Isolated UClass and UStruct derives with safe typed property accessors |
| | `AssetRegistry` | 3.6% | Header-only loose `.uasset`/`.umap` package scanning indexing all 3,871 `Content Examples` packages (71 maps) with zero rejections; `AssetRegistry.bin` & dependency graph pending |
| | `ImageCore` / `ImageWrapper` | 5.6% | `Runtime/ImageCore` (`ImageCoreDelta` UE delta decoding) + embedded PNG/JPEG thumbnail decoding; BCn/ASTC/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 5.2% | Borderless resizable Win32 window, `WindowsMessageInputDevice` raw mouse packets (`WM_INPUT`), DPI, double-click, capture, UTF-16 input and Unicode clipboard |
| | `InputCore` / `EnhancedInput` | 6.4% | `Runtime/InputCore`, `Plugins/EnhancedInput` (`EnhancedInputComponent`, Hold/HoldAndRelease/Tap/Pulse triggers, scripted Blueprint `ModifyRaw` modifiers, 8 `Content Examples` contexts) & classic `InputComponent`/`InputDelegateBinding`/`InputSettings`/`PlayerInput` |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 7.0% | `D3D12DumpGPU` per-pass resource capture, DXR 1.1 inline hardware raytracing (`D3D12RayTracing`/`D3D12RayTracingGeometry` BLAS/TLAS), `D3D12EditorPrimitives`, `D3D12UniformBuffer`, `D3D12ShadowDepth`, `D3D12LumenScreenProbeGather`, `D3D12LumenReflections`, VRAM `D3D12VertexBuffer`, `D3D12HZB`, MRT `BasePass` & deferred lighting, `RHICommandList` and `D3D12Query` |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 2.3% | `MaterialShader` & `HLSLMaterialTranslator` compiling native world-space/tangent-normal material graphs to DXC GBuffer shaders, plus in-memory includes & `ShaderMinifier` for mounted UE 6 shaders & BLAKE3 cache |
| | `RenderCore` | 1.5% | Native UE 6-format `DumpGPU` (`DumpGPU.rs`/`DumpGPU.html`), `PackedVector` (`R11G11B10F`/`RGB10A2`), permutation-keyed global shader map (`FGlobalShader`), external ClearPS/UAV clears, fullscreen vertex factory and root parameters; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 9.5% | Depth-tested `SimpleElementRenderer` billboards/arrows, UE 6 ACES RRT (`TonemapCommon.ush`), GPU histogram `PostProcessEyeAdaptation` (`D3D12EyeAdaptation`), refractive water & D3D12 cubemaps, cascaded `TranslucentLighting`, hardware `ShadowSetup` (point/spot/CSM), Subsurface shading, MRT `BasePassRendering` + `LightRendering` and `HZB` |
| | Static/Skeletal Render Geometry & Textures | 4.8% | Dedicated `Runtime/Landscape` (heightmap/normal decoding, 36-patch terrain rendering & collision queries), `ProceduralMeshComponent` (slicing, capping, UV1), D3D12 cubemaps, `SplineMeshComponent`, `MeshDescriptionLegacy`, `TextRenderComponent`, `InstancedStaticMesh`, `RawMesh` & `SkeletalMeshLODModel` |
| | Material Graph & Material Compilation | 5.7% | Saved per-map `MaterialInstanceDynamic` parameter overrides, `BumpOffset`, `MaterialExpressionDynamicParameter`, refractive/flame/depth-fade graphs, `MaterialAttributeDefinitions` layered attributes, `MaterialVertexShader` WPO, `MaterialCompiler/Registers` & `HLSLMaterialTranslator` |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 2.4% | `SkyAtmosphereLut` (Transmittance & Multi-Scattered Luminance LUTs matching UE 6 to `4.7e-6` / `8.7e-7` MAE), GPU histogram Auto-Exposure (`PostProcessEyeAdaptation`), stabilized directional CSM + cached point/spot shadow maps, `ExponentialHeightFog`, `SkyLight` SH capture and full UE 6 ACES RRT + log-domain film curve; VSM and TSR pending |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 6.7% | `LumenScreenSpaceBentNormal` short-range AO/bent-normal pass, D3D12 DXR 1.1 inline hardware ray-query tracing (`LumenHardwareRayTracingCommon.ush` with `TRIANGLE_CULL_DISABLE`), visible GGX normal sampling & temporal/spatial `LumenReflectionResolve`, off-screen `RayTracingScene`, directional `LumenScreenProbeFiltering`, temporal/adaptive screen probes (69% reuse) & CSM-shadowed GI |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` + `UMG` | 14.5% | Hinted FreeType2 (`FontCacheFreeType`) + NanoSVG (`SlateSVGRasterizer`) & fractional DPI Slate layouts hitting **`0.51` MAE (98.6% match)** across full 1920x1080 Editor chrome, plus `Runtime/UMG` (`UserWidget`/`SConstraintCanvas`/`MaterialUI`), `SMenuBuilder`, `SOutputLogView`, `SWidgetDrawer` and `FCompositeFont` |
| | `LevelEditor` + `UnrealEd` | 11.9% | Full `SHomeScreen` sidebar/project creation/startup prefs, searchable `LevelEditorMenu`, `SActorDetails`, Play In Editor (`PlayLevel`), `EditorActorFolders`, 1/2/3/4-pane viewports and Undo/Redo |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 13.8% | `SDetailsViewBase` section pills/transform channels/reset arrows & `SPropertyEditorAsset` thumbnails, full Content Drawer source groups/toolbar/import, dockable Output Log and Outliner folders |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 2.9% | `Persona`, `SkeletonEditor` & `EditorWidgets` (`STransportControl`, `SAnimNotifyPanel`, `AnimBlueprintPreview`, D3D12 `SkeletalMeshPreview`, `SBlendSpaceGridWidget`), D3D12 `STextureEditorViewport` & material previews |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 1.6% | Persistent `Level` embedded actor/mesh loading & native World Partition actors, `PostProcessVolume` blending, `DirectionalLight`, `PointLight`/`SpotLight`, `SkyAtmosphere`, `ExponentialHeightFog` and `SkyLight` |
| | `Launch` (UnrealGame) | 2.0% | `LaunchEngineLoop` spawns possessed `Character` at `PlayerStart`, drives Blueprint + `EnhancedInput` + `AnimInstance`, resolves bone cameras and renders frustum-culled textured first-person meshes |
| | **Blueprint VM / Kismet** | 8.3% | Executes embedded level Blueprints, `ScriptDelegate` event dispatchers, `CharacterScript`/`MeshComponentScript` possession & live material slot swaps, `ActorLifecycle`/`ActorTick`/`ActorInput`, `PrimitiveComponentOverlap`, vector/float `Timeline`s, `TimerManager`, latent delays & inherited interfaces |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 6.5% | Native Sequencer (`LevelSequencePlayer`, `MovieSceneDoubleChannel` 9-channel transforms), `PrimitiveComponentInput` pointer events & Win32 cursors, `LaunchPlayerController`, live PIE, `CameraStackTypes`, `SpringArmComponent`, `AIModule`/`NavigationSystem` & UMG HUDs across 8 `Content Examples` maps |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 2.6% | `Experimental/Chaos` (`ConvexTriangleSweep`, `GJK` sweep, `MTD`, `ConvexBuilder`, `TriangleMeshRaycast`), rigid-body mass/gravity/sliding/Blueprint impulses on sliced hulls, `CollisionProfile`, `SceneQuery`, `StaticMeshCollision`, `BodyInstance`/`BodySetup` & `ConvexElem` |
| | Animation / `SkeletalMesh` / `ControlRig` | 9.8% | `Plugins/Runtime/RigVM` (bytecode, branches, dispatch), `Plugins/Animation/ControlRig` (`AnimNode_ControlRig`, foot traces) & `Plugins/Experimental/FullBodyIK/PBIK` live on possessed character poses, plus `AnimInstance`/`ExposedValueHandler` state machines, `BlendSpace`/`AimOffset` & `AnimSync` |
| | Niagara & Cascade (VFX) | 5.3% | `Plugins/FX/Niagara` (`NiagaraDataInterfaceCurve`, `NiagaraEmitterInstance`, `NiagaraRendererRibbons`/`Meshes`/`Sprites`, event trails) & Cascade `FXSystem` (`ParticleModules_Orbit`/`Parameter`, transient Blueprint spawning, SubUV, translucent volume lighting, depth-fade & refractive flame/water) |
| | Audio / MetaSounds | 2.1% | `Runtime/Windows/AudioMixerXAudio2` buffered hardware output, `Runtime/AudioMixer`, `Runtime/SignalProcessing`, `SoundWave` decoding, `SoundCue`/`SoundNode`/`SoundNodeWavePlayer` graphs & `EditorAudio` Content Browser/PIE playback; MetaSounds pending |
| **Total** | **UE-Rust Overall** | **~3.52%** | 495 engine source files / 123,801 lines across Rust and HLSL; **Milestone 1.1 (`DumpGPU`) complete** & **Editor UI chrome aligned to `0.51` MAE (98.6% pixel match)** via FreeType2 + NanoSVG + fractional Slate layouts; 18-pass binary UE 6 diffing (`SceneDepth` `5.0e-6`, `DirectLighting` `2.0e-6`, `SkyAtmosphere` LUTs `8.7e-7`–`4.7e-6`, `GBuffer` `0.0`–`0.48%`), DXR 1.1 **Lumen** + `ScreenSpaceBentNormal`, UE 6 ACES RRT, `Runtime/Landscape`, `ProceduralMesh`, `LevelSequence`, `UMG`, Chaos, Cascade/**Niagara**, XAudio2 & `RigVM`/`ControlRig`/`PBIK` |
