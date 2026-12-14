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
| | `InputCore` / `EnhancedInput` | 4.2% | `Runtime/InputCore` (`WindowsPlatformInput`, side-specific modifiers/wheel) + `Plugins/EnhancedInput` (cross-package contexts, triggers, modifiers, subsystems & Blueprint dispatch) |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 5.6% | VRAM-resident indexed `D3D12VertexBuffer`, `D3D12HZB` 4-level hierarchical depth, MRT hardware `BasePass` GBuffer & deferred lighting, `RHICommandList`, `D3D12UploadHeap`, `D3D12ShaderResourceView`, `D3D12Wireframe`, `D3D12HitProxy`, `D3D12TextureCopy`/`Transfer`, `D3D12Adapter`, `D3D12UAV` and `D3D12Query` |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 2.3% | `MaterialShader` & `HLSLMaterialTranslator` compiling native world-space/tangent-normal material graphs to DXC GBuffer shaders, plus in-memory includes & `ShaderMinifier` for mounted UE 6 shaders & BLAKE3 cache |
| | `RenderCore` | 0.8% | Permutation-keyed global shader map (`FGlobalShader`), external ClearPS/UAV clears, fullscreen vertex factory and root parameters; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 6.8% | Full MRT hardware `BasePassRendering` + `LightRendering` deferred shading (Point/Spot/Directional/Sky/Emissive), hardware translucency & selection depth, `MeshDrawCommands` VRAM-resident indexed draws (8.5–11.8 ms on 2M-tri maps), `HZB`, `TextureStreamingManager`, `MeshPassProcessor`, `ConvexVolume` and ACES |
| | Static/Skeletal Render Geometry & Textures | 3.1% | `TextRenderComponent` & `Font` distance-field world text (3,404 `Content Examples` plaques), `InstancedStaticMesh`, `Runtime/RawMesh` (2.08M Welcome triangles), multi-material `StaticMeshRender`, `SkeletalMeshLODModel`, `SkinnedMeshCPUSkinning`, `ImageCoreDelta` & Kraken/zlib decoding |
| | Material Graph & Material Compilation | 4.2% | `MaterialVertexShader` WPO displacement, `MaterialInterface` (`BLEND_Masked`/`BLEND_Additive`/animated), `MaterialCompiler/Registers`, `MaterialExpressionTextureObject`, `HLSLMaterialTranslator` & `MaterialShader` compiling `Content Examples` graphs to DXC |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 0.8% | `SkyAtmosphere` single scattering, `ExponentialHeightFog`, `SkyLight` SH capture and ACES filmic tone mapping; VSM and TSR pending |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 3.1% | `LumenReflectionTracing` (`D3D12LumenReflections`) against native D32 reversed-Z depth with `PostProcessVolume` controls, HZB `LumenScreenProbeTracing`, `LumenScreenProbeGather` diffuse/emissive GI & `LumenScreenProbeFiltering`; temporal & adaptive screen probes in progress |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` | 12.1% | `SlateRHIResourceManager` GPU texture previews, `SMenuBuilder` searchable menus, dockable `SOutputLogView`, resizable `SWidgetDrawer`, `SNumericEntryBox`, `SlateCachedElementData`, `FCompositeFont` and `FAppStyle` SVGs |
| | `LevelEditor` + `UnrealEd` | 11.9% | Full `SHomeScreen` sidebar/project creation/startup prefs, searchable `LevelEditorMenu`, `SActorDetails`, Play In Editor (`PlayLevel`), `EditorActorFolders`, 1/2/3/4-pane viewports and Undo/Redo |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 13.8% | `SDetailsViewBase` section pills/transform channels/reset arrows & `SPropertyEditorAsset` thumbnails, full Content Drawer source groups/toolbar/import, dockable Output Log and Outliner folders |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 2.9% | `Persona`, `SkeletonEditor` & `EditorWidgets` (`STransportControl`, `SAnimNotifyPanel`, `AnimBlueprintPreview`, D3D12 `SkeletalMeshPreview`, `SBlendSpaceGridWidget`), D3D12 `STextureEditorViewport` & material previews |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 1.6% | Persistent `Level` embedded actor/mesh loading & native World Partition actors, `PostProcessVolume` blending, `DirectionalLight`, `PointLight`/`SpotLight`, `SkyAtmosphere`, `ExponentialHeightFog` and `SkyLight` |
| | `Launch` (UnrealGame) | 2.0% | `LaunchEngineLoop` spawns possessed `Character` at `PlayerStart`, drives Blueprint + `EnhancedInput` + `AnimInstance`, resolves bone cameras and renders frustum-culled textured first-person meshes |
| | **Blueprint VM / Kismet** | 4.2% | Executes UE 6 Kismet bytecode (`ScriptCore`/`ScriptArray`/`PropertyStruct`), `KismetArrayLibrary`, `KismetMathLibrary`, `KismetSystemLibrary`, `LatentActionManager` tick delays, spatial pins & inherited event graphs |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 4.9% | Live PIE (`PlayLevel`), `PlayerController`, `PlayerCameraManager`, `SpringArmComponent`/`SpringArmLag`, `Runtime/AIModule` (`GraphAStar`, `PathFollowingComponent`) & `Runtime/NavigationSystem` driving First-Person, Third-Person & Top-Down templates |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 0.9% | `Experimental/Chaos` crate (`GJK` capsule sweep, `TriangleMeshImplicitObject` BVH queries), `BodySetup`, `BoxElem` and `ConvexElem`; rigid-body dynamics pending |
| | Animation / `SkeletalMesh` / `ControlRig` | 9.8% | `Plugins/Runtime/RigVM` (bytecode, branches, dispatch), `Plugins/Animation/ControlRig` (`AnimNode_ControlRig`, foot traces) & `Plugins/Experimental/FullBodyIK/PBIK` live on possessed character poses, plus `AnimInstance`/`ExposedValueHandler` state machines, `BlendSpace`/`AimOffset` & `AnimSync` |
| | Niagara (VFX) | 1.8% | `Plugins/FX/Niagara` (`NiagaraSystem`/`Instance`/`Emitter`/`ParameterStore`, `Stateless` distributions/sim, `NiagaraRendererMeshes` & `NiagaraRendererSprites` with `MaterialExpressionParticleColor` batched additive D3D12 draws) |
| | Audio / MetaSounds | 2.1% | `Runtime/Windows/AudioMixerXAudio2` buffered hardware output, `Runtime/AudioMixer`, `Runtime/SignalProcessing`, `SoundWave` decoding, `SoundCue`/`SoundNode`/`SoundNodeWavePlayer` graphs & `EditorAudio` Content Browser/PIE playback; MetaSounds pending |
| **Total** | **UE-Rust Overall** | **~2.23%** | 373 engine source files / 87,844 lines across Rust and HLSL, with MRT hardware D3D12 GBuffer & Deferred Lighting, **Lumen** D32 screen reflections & HZB probe tracing, VRAM-resident indexed draws (10x faster), `Content Examples` live rendering, XAudio2/`SoundCue`, **Niagara**, `RigVM`/`ControlRig`/`PBIK`, Chaos and 6/6 Starship sub-panels |
