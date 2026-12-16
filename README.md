# UE-Rust

A Rust rewrite of **Unreal Engine 6 (latest `ue6-main` development branch)** targeting 1:1 structural and naming parity, full subsystem fidelity — including **Lumen**, **Nanite**, **MegaLights**, and **Verse** — Rust-native build tooling (`ubt`), a 1:1 UE-style Slate editor, and direct execution of unmodified non-C++ Unreal Engine sample projects.

For architecture rules, build/test/launch workflows, coding standards, and contribution guidelines, see [AGENTS.md](AGENTS.md). Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).

## Run

Requires Windows x64 (D3D12), Rust, and the Windows SDK:

```bash
cargo ubt launch editor
```

## Progress

| Category | Module | Progress | Summary |
| --- | --- | :---: | --- |
| Build & Project Infrastructure | `UnrealBuildTool` (`ubt`) | 7.3% | Release verification, `dump-diff` UE 6 `DumpGPU` comparison & inspection, editor/runtime launch, Blueprint `--invoke`, visual diff |
| | `Projects` (`.uproject` / `.uplugin`) | 8.0% | `.uproject` and template project parsing; `.uplugin` and plugin graph pending |
| | `ConfigCacheIni` (`.ini`) & `EngineCore` (`Scalability`) | 5.2% | INI hierarchy, `Scalability` budgets from `BaseScalability.ini`, startup/default map & editor settings persistence |
| | UAT / Cook / Pak / IoStore / Zen | 0.6% | Off-thread local Zen service verification; UAT, Cook, Pak, and IoStore pending |
| Core Runtime & Native Assets | `Core` | 1.6% | Math (`Float16`, `SHMath`), archives, `CompactBinary`, `crc32fast` `CompressedBuffer`, culture, `FText` formatting & `.locres` |
| | `CoreUObject` | 2.8% | `slotmap`-backed `FUObjectArray`, package tables, `BulkData`, `UFunction`/`FField`, Kismet VM & property serialization |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | `UClass` and `UStruct` derives with safe typed property accessors |
| | `AssetRegistry` | 3.6% | Header-only `.uasset`/`.umap` scanner indexing all 3,871 `Content Examples` packages; `AssetRegistry.bin` pending |
| | `ImageCore` / `ImageWrapper` | 5.6% | UE delta decoding plus embedded PNG/JPEG thumbnails; BCn, ASTC, and HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 5.2% | Borderless resizable Win32 window, raw mouse (`WM_INPUT`), DPI, UTF-16 text input, and Unicode clipboard |
| | `InputCore` / `EnhancedInput` | 6.4% | `EnhancedInput` triggers/modifiers across 8 `Content Examples` contexts plus classic `PlayerInput` & delegate bindings |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 7.8% | D3D12 deferred rendering, DXR 1.1 BLAS/TLAS raytracing, Lumen/HZB/Bloom/Fog/Shadow passes, native `DumpGPU` & VRAM buffers |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 2.3% | `HLSLMaterialTranslator` to DXC GBuffer shaders, mounted UE 6 shader includes, minifier & BLAKE3 cache |
| | `RenderCore` | 5.2% | Branded `'graph` RDG (`bumpalo`, `bytemuck`, `#[derive(FShaderParameters)]`), live D3D12 pass scheduling, `DumpGPU`, `HZB` & `FGlobalShader` |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 12.1% | Sub-0.001 GBuffer parity, Branded RDG scene/fog/LUT/overlay pipeline, 6-level Bloom, GPU `EyeAdaptation`, ACES RRT & hardware shadows |
| | Static/Skeletal Render Geometry & Textures | 5.1% | `StaticMeshDescription`, `Landscape` terrain & collision, `ProceduralMesh`, `SplineMesh`, `InstancedStaticMesh`, cubemaps & `SkeletalMesh` LODs |
| | Material Graph & Material Compilation | 5.7% | Per-map `MaterialInstanceDynamic` overrides, layered attributes, WPO, refractive/depth-fade graphs & `HLSLMaterialTranslator` |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 2.4% | `SkyAtmosphere` LUTs (`1e-6` MAE), GPU histogram auto-exposure, directional CSM & point/spot shadows, height fog; VSM & TSR pending |
| | **Nanite** | 1.1% | `NaniteBuilder` leaf quantization/octahedral normals, compressed GPU transforms & raster-batch routing; cluster DAG & VisBuffer pending |
| | **Lumen** | 21.8% | Surface Cache feedback & compressed pages, card-traced probes/reflections, tile-culled direct lighting, DXR shadow masks & indirect radiosity |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` + `UMG` | 15.2% | FreeType2 + NanoSVG Starship UI (`0.06` RGB MAE across non-3D Editor chrome), `UMG` widgets, menus, Output Log & composite fonts |
| | `LevelEditor` + `UnrealEd` | 11.9% | Home screen, searchable menus, actor details, Play In Editor, actor folders, 1–4 pane viewports & Undo/Redo |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 13.8% | Details view sections & asset thumbnails, Content Drawer source groups/import, dockable Output Log & Outliner folders |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 2.9% | `Persona`, `SkeletonEditor`, BlendSpace & AnimNotify panels, plus D3D12 skeletal, texture & material previews |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 1.6% | Persistent `Level` & World Partition actors, `PostProcessVolume` blending, directional/local lights, sky, fog & `Curves` |
| | `Launch` (UnrealGame) | 2.0% | `LaunchEngineLoop` character spawning at `PlayerStart` with Blueprint, `EnhancedInput`, `AnimInstance` & first-person rendering |
| | **Blueprint VM / Kismet** | 8.3% | Level Blueprint execution, delegates, possession, live material swaps, lifecycle/overlap events, timelines, timers & latent delays |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 6.5% | Native `LevelSequence` playback, pointer events, PIE, `SpringArm`/camera stack, `AIModule`/`NavigationSystem` & UMG HUDs across 8 maps |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 21.4% | 1:1 rigid solver, AABB/BVH broadphase, GJK/EPA/manifolds, joints, CCD, clustering, XPBD cloth/softs, heightfield & suspension (`SimOracle` verified) |
| | Animation / `SkeletalMesh` / `ControlRig` | 9.8% | `RigVM`, `ControlRig` & `PBIK` live on possessed characters, plus `AnimInstance` state machines, `BlendSpace`/`AimOffset` & `AnimSync` |
| | Niagara & Cascade (VFX) | 41.8% | Full 1:1 `VectorVM` + 18-step optimizer (180-snapshot UE 6 Golden parity), Niagara DataChannels/SimCache/scalability, 6 renderers, 30+ DIs & Cascade |
| | Audio / MetaSounds | 49.5% | 1:1 `SignalProcessing` (`rustfft` FFT/convolution, filters, reverb, STFT, granulator, Opus/WAV) + `AudioMixer` (submix DAG, `Quartz`, `SoundFileIO`, decoders, XAudio2); MetaSounds pending |
| **Total** | **UE-Rust Overall** | **~9.77%** | **954 engine files / 274,856 LOC** (1,089 files / 324,273 total LOC with tests); **M1.1 (`DumpGPU`) & M1.2 (Welcome baseline) complete**, **M1.3 strict pixel alignment in progress** (`SlateOutputTexture` `0.00535`, `Tonemap` `0.00846`, `EyeAdaptation` `1.005x`), Branded RDG & 10 core crates live, `M1.4`–`M1.8` flattened (70 maps) |
