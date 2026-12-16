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

### Milestone 1.2 — Primary Viewpoint (`ExampleProjectWelcome`) Pass-by-Pass & UI Pixel Parity (In Progress)
- Lock onto the primary `Content Examples` camera viewpoint (`ExampleProjectWelcome`) and drive side-by-side `DumpGPU` pass-by-pass convergence together with the surrounding `1920x1080` Slate Editor UI:
  - **Editor UI Chrome & Typography**: Hinted FreeType2 + NanoSVG Starship layout, tabs, menus, Outliner, Details, Content Browser, and Output Log.
  - **BasePass, Shadows & Direct Lighting**: Hardware D3D12 MRT GBuffer, DXC material-graph compilation, conservative HZB, stabilized CSM / local shadows, SkyAtmosphere LUTs, ExponentialHeightFog, and shadowed Volumetric Fog.
  - **Lumen Global Illumination & Reflections**: Mesh Cards & Surface Cache capture, Screen Probe Gather with temporal bent-normal/probe reprojection, Sparse Radiance Cache, DXR 1.1 hardware ray tracing, and GGX Reflections.
  - **Post-Processing & Presentation**: Parallel GPU histogram EyeAdaptation, 6-level Gaussian Bloom, UE 6 ACES RRT tonemapping, 3D world text, and TSR / temporal anti-aliasing.
- **Exit Criteria**: Pixel-for-pixel visual parity across both the 3D viewport and Editor UI on the primary viewpoint with no hand-coded pixel compensations.

### Milestone 1.3 — Full `Content Examples` Map Coverage & Non-Rendering White-Box Parity (In Progress, Tiered Easy → Hard)
All remaining 70 `.umap` files (63 showcase maps + 7 sublevels) in `Content Examples` are split into 5 progressive tiers ordered from lowest to highest subsystem complexity, paired with white-box UE 6 `SimOracle` / `VectorVM` Golden / `Audio` parity gates:

- **Shared Architectural Foundation (In Progress)**:
  - **Render Dependency Graph (RDG) & Safe Shader Parameters**: Branded-lifetime (`'graph`) `FRDGBuilder` (`RenderCore/Public/RenderGraphBuilder.rs`) with pass-scoped `Srv`/`Uav`/`Rtv` handles, automated D3D12 barrier transitions/culling, `#[derive(FShaderParameters)]` + `bytemuck::Pod` GPU buffers, and `FFrameArena<'frame>` transient frame allocations.
  - **Non-Rendering White-Box Parity**: Continuous 1:1 translation and `SimOracle` / Golden verification across **Chaos Physics**, **SignalProcessing / AudioMixer**, and **Niagara / VectorVM**.

- **M1.3.1 — Static Geometry, Core Materials, Realtime Lighting & Post-Processing (Tier 1 · Easiest · 11 maps)**:
  - Builds directly on M1.2's BasePass, Material Graph, Lumen, and RDG pipeline with minimal new subsystem dependencies:
  - `Geometry/StaticMeshes`, `Geometry/FBX_Import_Options`, `Material/Material_Properties`, `Material/Material_Instances`, `Material/Material_Nodes`, `Material/Material_Decals`, `Material/Material_Advanced`, `Lighting/Lighting_Realtime`, `Level/Level_PostProcessing`, `Level/Level_Volumes`, `Misc/Math_Hall`.

- **M1.3.2 — Specialized Materials, UI, Core Blueprints & Core Audio (Tier 2 · Easy-Medium · 14 maps)**:
  - Extends specialized material shading (POM, PivotPainter, Skin/Subsurface), pure-Rust UMG/CommonUI/SlatePostBuffer, Paper2D, core Blueprint VM + EnhancedInput, and standard `AudioMixer` playback:
  - `Material/Material_ParallaxOcclusionMapping`, `Material/Material_PivotPainter`, `Material/Material_PivotPainter2`, `Material/Material_Skin_SubsurfaceRendering`, `UI/UI_UMG`, `UI/UI_SlatePostBuffer`, `UI/UI_CommonUI`, `Misc/Paper2D`, `Blueprint/Blueprint_Overview`, `Blueprint/Blueprint_Communication`, `Blueprint/Blueprint_Input_Examples`, `Blueprint/Blueprint_EnhancedInput`, `Blueprint/Blueprint_Mouse_Interaction`, `Audio/Audio`.

- **M1.3.3 — Procedural Geometry, Level Streaming / Landscape, Core Physics & Core Niagara (Tier 3 · Medium · 19 maps: 12 main + 7 sublevels)**:
  - Connects spline/procedural meshes, render targets, level streaming / Data Layers / World Partition, Landscape, and wires live Chaos rigid-body physics and Niagara particle simulation into the Editor/PIE runtime:
  - `Blueprint/Blueprint_Advanced`, `Blueprint/Blueprint_Splines`, `Blueprint/Blueprint_ProceduralMesh`, `Blueprint/Blueprint_RenderToTarget`, `Blueprint/Blueprint_EditorUtilities`, `Level/Level_Scripting`, `Level/Level_Streaming` (+ `StreamingLevels/StreamingLevel_{Sky,1..5}`), `Level/Level_DataLayers`, `Level/Level_WorldPartitionStreaming`, `Level/Level_Landscape`, `Physics/Physics` (+ `Physics/SubLevels/ChaosExamples_Lighting`), `VFX/Niagara_Particles`.

- **M1.3.4 — Skeletal Animation, Sequencer, AI / Navigation & Advanced Physics / Niagara (Tier 4 · Medium-Hard · 16 maps)**:
  - Full skeletal animation, MorphTargets, Retargeting, IKRig, ControlRig, Choosers, PhysicalAnimation, Sequencer, NavMesh & StateTree AI, Chaos Cloth, advanced Niagara + Data Channels, Blueprint networking, and Modeling Tools:
  - `Animation/Animation_Basics`, `Animation/Animation_MorphTargets`, `Animation/Animation_Retargeting`, `Animation/Animation_IKRig`, `Animation/Animation_ControlRig`, `Animation/Animation_Choosers`, `Animation/PhysicalAnimation`, `Animation/Sequencer`, `AI/AI_NavMesh`, `AI/AI_StateTree`, `AI/AI_StateTreeAIController`, `Physics/Physics_Cloth`, `VFX/Niagara_Advanced_Particles`, `VFX/Niagara_Data_Channels`, `Blueprint/Blueprint_Network`, `Geometry/Geometry_ModelingTools`.

- **M1.3.5 — Heavyweight Next-Gen Flagship Subsystems (Tier 5 · Hardest · 10 maps)**:
  - Dedicated flagship subsystems, each tackled as a focused vertical milestone:
  - `Geometry/Geometry_Nanite` (full Nanite cluster DAG, VisBuffer, software/hardware rasterization), `Material/Material_Substrate` (full Substrate layered shading), `Physics/Physics_Destruction` (Chaos GeometryCollection fracture), `VFX/Niagara_Fluids` (GPU Grid2D/3D fluid simulation), `Audio/Audio_Metasounds` (MetaSounds audio synthesis graph), `Animation/Animation_Grooms` (hair strands/cards), `Animation/Animation_Deformer` (GPU mesh deformer graph), `Animation/Animation_PhysicsControl`, `Level/Level_PCG` (Procedural Content Generation graph), `AI/AI_Mass` (Mass ECS crowd simulation).

## Milestone 2 — Complete UE 6 Subsystem Parity & Unmodified Sample Projects

- **Next-Gen Rendering**: Full **Lumen** (Hardware/Software RT + Surface Cache + Radiance Cache), **Nanite** (Foliage/Tessellation/Cluster DAG), **MegaLights**, **Virtual Shadow Maps**, **TSR**, and native **VulkanRHI**.
- **Scripting & Audio**: **Verse** language compiler and runtime VM, plus **MetaSounds** graph synthesis.
- **Large Worlds & Asset Pipeline**: Full **World Partition**, **Cook**, **Pak**, **IoStore** (`.utoc` / `.ucas`), **Zen** storage/cache, and full-featured Asset Editors (`Material`, `Blueprint`, `Persona`, `Sequencer`, `Landscape`).
- **Ultimate Acceptance**: Directly open, edit, PIE, and run unmodified non-C++ Unreal Engine 6 sample projects cleanly with full visual and runtime parity.
