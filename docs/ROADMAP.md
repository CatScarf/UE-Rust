# UE-Rust Roadmap

UE-Rust is organized around concrete acceptance milestones targeting 1:1 structural, algorithmic, visual, and runtime parity with Unreal Engine 6 (`ue6-main`).

## Foundation (Completed)

- Cargo workspace (`unsafe_code = "deny"`), Rust-native `ubt` toolchain (`Engine/Source/Programs/UnrealBuildTool`), and independent `Tests/` harness.
- Core runtime layers: `Core`, `CoreUObject` with isolated proc-macro reflection (`CoreUObjectMacros`), native `.uasset` / `.umap` / `.uproject` / `AssetRegistry` loading, `ApplicationCore`, `InputCore` / `EnhancedInput`, native `RHI` + `D3D12RHI`, DXC shader pipeline (`ShaderCompilerCommon`, `ShaderFormatD3D`), and pure Rust `SlateCore` / `Slate` / `SlateRHIRenderer` Editor UI.

## Milestone 1 — Official UE 6 `Content Examples` Full Coverage & Pixel Parity

Directly open the unmodified official Unreal Engine 6 `Content Examples` project, cover every showcase map and engine feature, and achieve pixel-for-pixel visual and behavioral parity with official UE 6.

### Milestone 1.1 — Native `DumpGPU` Per-Pass Frame Capture & Diff (Completed)
- Implemented UE 6-aligned `DumpGPU` single-frame pass capture across `RenderCore`, `Renderer`, and `D3D12RHI`, recording intermediate render targets and buffers (GBuffers, SceneDepth, HZB, ShadowDepth, Lumen Screen Probes / Bent Normal / Radiance Cache / Reflections, SceneColor, VolumetricFog, EyeAdaptation, Bloom, Tonemap, and Slate UI), pass metadata, and GPU timings.
- Built `ubt` pass-by-pass comparison and inspection tooling (`DumpDiff`, `DumpParameters`, `DumpRegions`, `DumpHistogram`, `DumpProbe`, `DumpRadianceCache`, `DumpHZB`) to diff UE-Rust captures directly against official UE 6 `DumpGPU` dumps.

### Milestone 1.2 — Primary Viewpoint (`ExampleProjectWelcome`) Baseline Alignment (Completed)
- Locked onto the primary `Content Examples` camera viewpoint (`ExampleProjectWelcome`) and achieved baseline structural, lighting, and UI convergence together with the Branded `'graph` Render Dependency Graph:
  - **Editor UI Chrome & Typography**: Hinted FreeType2 + NanoSVG Starship layout, tabs, menus, Outliner, Details, Content Browser, and Output Log (`0.098` non-3D sRGB8 MAE, `99.0%` pixels `≤ 2`).
  - **BasePass, Shadows & Direct Lighting**: Hardware D3D12 MRT GBuffer (`GBufferC` `0.00014`, `GBufferB` `0.00029`, `GBufferA` `0.00071`), DXC material-graph compilation, conservative HZB, stabilized CSM / local shadows, SkyAtmosphere LUTs (`1.000`), ExponentialHeightFog, and shadowed Volumetric Fog.
  - **Lumen Global Illumination & Reflections**: Mesh Cards & Surface Cache capture, Screen Probe Gather (`ScreenSpaceBentNormal` `0.00029`), Sparse Radiance Cache (`0.01078`), DXR 1.1 hardware ray tracing, and GGX Reflections (`ReflectionResolve` `0.00851`).
  - **Post-Processing & Presentation**: Parallel GPU histogram EyeAdaptation (`0.09834`, ratio `0.994`), 6-level Gaussian Bloom (`BloomY` `0.00008`), UE 6 ACES RRT + filmic color grading LUTs (`Tonemap` linear `0.00914`), FXAA, multisampled editor overlays, spatial upscaling, and full-frame `SlateOutputTexture` linear `0.00581` (`RMSE 0.02343`).

### Milestone 1.3 — Primary Viewpoint (`ExampleProjectWelcome`) Strict Pixel-for-Pixel Alignment (Completed)
- Eliminated all remaining human-visible color-tone, indirect-lighting, reflection, anti-aliasing, and editor-primitive gaps on the primary viewpoint against multi-frame converged official UE 6 references with zero hand-coded pixel compensations:
  - **Lumen Surface Cache, HWRT & Card Fidelity**: Aligned inline Lumen AHS traversal, card shadow any-hit filtering, Nanite fallback mesh usage for Lumen card capture and hardware ray tracing, disabled card-shadow self-intersection flags, and reflection feedback bias.
  - **Screen Probe Rough Specular & Authoring Overlays**: Applied short-range bent-normal spherical-gaussian directional visibility to rough specular gather (`LumenScreenProbeGather.usf` / `LumenScreenProbeGatherTemporal.usf`) and resolved MSAA editor depth for authoring overlay occlusion and subpixel sprite projection.
- **Verified Converged Results (All Exit Criteria Passed)**:
  - **3D Viewport `Tonemap`**: `sRGB8 MAE = 1.103` (`<= 1.50`), `sRGB8 RMSE = 3.126` (`<= 4.00`), per-channel `C/R = [1.004, 1.004, 1.008]` (`±3%`).
  - **`SceneColor`**: `linear_MAE = 0.000696`, per-channel `C/R = [0.992, 0.992, 0.993]` (`±3%`).
  - **Full-Frame `SlateOutputTexture` (1920×1080)**: `sRGB8 MAE = 0.771`, `sRGB8 RMSE = 3.317`.

### Milestone 1.4 — Static Geometry, Core Materials, Realtime Lighting & Post-Processing (Completed · 11 maps)
- **Shared Architectural Foundation (Completed)**: Branded-lifetime (`'graph`) Render Dependency Graph (`RenderCore/Public/RenderGraphBuilder.rs`) with pass-scoped `Srv`/`Uav`/`Rtv` handles, `bumpalo` frame allocator, `#[derive(FShaderParameters)]` + `bytemuck::Pod` GPU buffers, and `slotmap`-backed `FUObjectArray`.
- Verified across all 11 core showcase maps (100% resolved material bindings and zero unresolved geometry or assets), covering CustomDepth/Stencil, `RectLight` LTC + IES profiles, projected Deferred Decals, equirectangular `TSF_BGRE8` LongLat HDR cubemap decoding, white balance, 2D LUT color grading, chromatic aberration, bloom dirt masks, ambient cubemap compositing, instanced bokeh lens flares, velocity motion blur, blendable post-process materials, and brush-bounded level volumes:
  - `Geometry/StaticMeshes`, `Geometry/FBX_Import_Options`, `Material/Material_Properties`, `Material/Material_Instances`, `Material/Material_Nodes`, `Material/Material_Decals`, `Material/Material_Advanced`, `Lighting/Lighting_Realtime`, `Level/Level_PostProcessing`, `Level/Level_Volumes`, `Misc/Math_Hall`.

### Milestone 1.5 — Specialized Materials, UI, Core Blueprints & Core Audio (Completed · 14 maps)
- Extends specialized material shading (POM, PivotPainter, Skin/Subsurface), pure-Rust UMG / CommonUI / SlatePostBuffer, Paper2D, core Blueprint VM + EnhancedInput, and 1:1 `SignalProcessing` / `AudioMixer` playback (verified against white-box UE 6 audio references):
  - `Material/Material_ParallaxOcclusionMapping`, `Material/Material_PivotPainter`, `Material/Material_PivotPainter2`, `Material/Material_Skin_SubsurfaceRendering`, `UI/UI_UMG`, `UI/UI_SlatePostBuffer`, `UI/UI_CommonUI`, `Misc/Paper2D`, `Blueprint/Blueprint_Overview`, `Blueprint/Blueprint_Communication`, `Blueprint/Blueprint_Input_Examples`, `Blueprint/Blueprint_EnhancedInput`, `Blueprint/Blueprint_Mouse_Interaction`, `Audio/Audio`.
- **Verified Subsystems (All 14 Maps Passing `unresolved=0`)**: Paper2D (`UPaperSprite`, `UPaperFlipbook`, `UPaperSpriteComponent`, `UPaperFlipbookComponent`, 31 collision hulls & sprite sampler MIDs), specialized materials (POM, PivotPainter, PivotPainter2, Skin/Subsurface), `USoundAttenuation` / `AAudioVolume` / `UReverbEffect` / `UAudioComponent` (sphere/box/capsule/cone & air-absorption LPF), `FSlatePostBufferBlurProxy` separable Gaussian post-buffer blur, and `UWidgetComponent` Blueprint SCS quad bounds & hit-test projection.

### Milestone 1.6 — Procedural Geometry, Level Streaming / Landscape, Core Chaos Physics & Core Niagara VFX (In Progress · 19 maps: 12 main + 7 sublevels)
- Connects spline/procedural meshes, render targets, level streaming / Data Layers / World Partition, Landscape, and wires 1:1 **Chaos** rigid-body physics (verified via `SimOracle`) and **Niagara / VectorVM** particle simulation (verified via UE 6 `VectorVM` Golden tests) into live Editor/PIE worlds:
  - `Blueprint/Blueprint_Advanced`, `Blueprint/Blueprint_Splines`, `Blueprint/Blueprint_ProceduralMesh`, `Blueprint/Blueprint_RenderToTarget`, `Blueprint/Blueprint_EditorUtilities`, `Level/Level_Scripting`, `Level/Level_Streaming` (+ `StreamingLevels/StreamingLevel_{Sky,1..5}`), `Level/Level_DataLayers`, `Level/Level_WorldPartitionStreaming`, `Level/Level_Landscape`, `Physics/Physics` (+ `Physics/SubLevels/ChaosExamples_Lighting`), `VFX/Niagara_Particles`.

### Milestone 1.7 — Skeletal Animation, Sequencer, AI / Navigation & Advanced Physics / Niagara (Planned · 16 maps)
- Full skeletal animation, MorphTargets, Retargeting, IKRig, ControlRig, Choosers, PhysicalAnimation, Sequencer, NavMesh & StateTree AI, Chaos Cloth, advanced Niagara + Data Channels, Blueprint networking, and Modeling Tools:
  - `Animation/Animation_Basics`, `Animation/Animation_MorphTargets`, `Animation/Animation_Retargeting`, `Animation/Animation_IKRig`, `Animation/Animation_ControlRig`, `Animation/Animation_Choosers`, `Animation/PhysicalAnimation`, `Animation/Sequencer`, `AI/AI_NavMesh`, `AI/AI_StateTree`, `AI/AI_StateTreeAIController`, `Physics/Physics_Cloth`, `VFX/Niagara_Advanced_Particles`, `VFX/Niagara_Data_Channels`, `Blueprint/Blueprint_Network`, `Geometry/Geometry_ModelingTools`.

### Milestone 1.8 — Heavyweight Next-Gen Flagship Subsystems (Planned · 10 maps)
- Dedicated flagship subsystems, each tackled as a focused vertical milestone:
  - `Geometry/Geometry_Nanite` (full Nanite cluster DAG, VisBuffer, software/hardware rasterization), `Material/Material_Substrate` (full Substrate layered shading), `Physics/Physics_Destruction` (Chaos GeometryCollection fracture), `VFX/Niagara_Fluids` (GPU Grid2D/3D fluid simulation), `Audio/Audio_Metasounds` (MetaSounds audio synthesis graph), `Animation/Animation_Grooms` (hair strands/cards), `Animation/Animation_Deformer` (GPU mesh deformer graph), `Animation/Animation_PhysicsControl`, `Level/Level_PCG` (Procedural Content Generation graph), `AI/AI_Mass` (Mass ECS crowd simulation).

## Milestone 2 — Complete UE 6 Subsystem Parity & Unmodified Sample Projects

- **Next-Gen Rendering**: Full **Lumen** (Hardware/Software RT + Surface Cache + Radiance Cache), **Nanite** (Foliage/Tessellation/Cluster DAG), **MegaLights**, **Virtual Shadow Maps**, **TSR**, and native **VulkanRHI**.
- **Scripting & Audio**: **Verse** language compiler and runtime VM, plus **MetaSounds** graph synthesis.
- **Large Worlds & Asset Pipeline**: Full **World Partition**, **Cook**, **Pak**, **IoStore** (`.utoc` / `.ucas`), **Zen** storage/cache, and full-featured Asset Editors (`Material`, `Blueprint`, `Persona`, `Sequencer`, `Landscape`).
- **Ultimate Acceptance**: Directly open, edit, PIE, and run unmodified non-C++ Unreal Engine 6 sample projects cleanly with full visual and runtime parity.
