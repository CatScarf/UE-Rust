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

### Milestone 1.3 — Full `Content Examples` Map Coverage & Non-Rendering White-Box Parity (In Progress)
- Expand verified visual and runtime parity across all remaining `Content Examples` showcase maps:
  - **Render Dependency Graph (RDG) & Safe Shader Parameters**: Branded-lifetime (`'graph`) `FRDGBuilder` (`RenderCore/Public/RenderGraphBuilder.rs`) with pass-scoped `Srv`/`Uav`/`Rtv` handles, automated D3D12 barrier transitions/culling, `#[derive(FShaderParameters)]` + `bytemuck::Pod` GPU buffers, and `FFrameArena<'frame>` transient frame allocations.
  - **Rendering & Graphics**: Lighting, Materials, Post-Processing, Decals, Landscapes, Procedural/Spline Meshes, full **Nanite** (cluster DAG, VisBuffer, software/hardware rasterization), **Virtual Shadow Maps (VSM)**, and **TSR**.
  - **Chaos Physics**: 1:1 `TAABBTree` / `TBoundingVolumeHierarchy`, collision manifolds, PBD rigid-body evolution, islands, joints, CCD, character ground constraints, rigid clustering, XPBD cloth, implicit shapes/heightfields, and vehicle suspension, verified against white-box UE 6 `SimOracle` snapshots.
  - **Audio (`SignalProcessing` & `AudioMixer`)**: 1:1 DSP filters, delays, envelopes, dynamics, reverb/FDN, modulation, FFT, Ambisonics, submix DAG, buses, effects, and XAudio2 output, verified sample-by-sample against UE 6 golden responses.
  - **VFX (`Niagara` & Cascade)**: 1:1 `NiagaraDataSet`, `VectorVM` runtime (verified against official UE 6 `VectorVM` Golden tests), data interfaces, simulation stages, sprite/ribbon/mesh renderers, and Cascade emitters.
  - **Gameplay, Animation & UI**: Blueprint VM / Kismet, `RigVM` / `ControlRig` / `PBIK`, `AnimInstance` state machines, `BlendSpace` / `AimOffset`, `LevelSequence` (Sequencer), `UMG`, `AIModule` / `NavigationSystem`, and interactive PIE gameplay.

## Milestone 2 — Complete UE 6 Subsystem Parity & Unmodified Sample Projects

- **Next-Gen Rendering**: Full **Lumen** (Hardware/Software RT + Surface Cache + Radiance Cache), **Nanite** (Foliage/Tessellation/Cluster DAG), **MegaLights**, **Virtual Shadow Maps**, **TSR**, and native **VulkanRHI**.
- **Scripting & Audio**: **Verse** language compiler and runtime VM, plus **MetaSounds** graph synthesis.
- **Large Worlds & Asset Pipeline**: Full **World Partition**, **Cook**, **Pak**, **IoStore** (`.utoc` / `.ucas`), **Zen** storage/cache, and full-featured Asset Editors (`Material`, `Blueprint`, `Persona`, `Sequencer`, `Landscape`).
- **Ultimate Acceptance**: Directly open, edit, PIE, and run unmodified non-C++ Unreal Engine 6 sample projects cleanly with full visual and runtime parity.
