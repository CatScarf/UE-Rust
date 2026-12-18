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
| Build & Project Infrastructure | `UnrealBuildTool` (`ubt`) | 7.3% | Build/test CLI, `DumpGPU` diff, launch & visual diff |
| | `Projects` (`.uproject` / `.uplugin`) | 8.0% | `.uproject` & templates; `.uplugin` pending |
| | `ConfigCacheIni` (`.ini`) & `EngineCore` (`Scalability`) | 5.2% | INI hierarchy, scalability budgets & editor prefs |
| | UAT / Cook / Pak / IoStore / Zen | 0.6% | Local Zen check; UAT/Cook/Pak/IoStore pending |
| Core Runtime & Native Assets | `Core` | 1.6% | Math, archives, `CompactBinary`, `crc32fast` & `FText` |
| | `CoreUObject` | 2.8% | `slotmap` `FUObjectArray`, packages, `BulkData` & VM |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | `UClass` / `UStruct` derives & typed accessors |
| | `AssetRegistry` | 3.6% | Loose `.uasset`/`.umap` scanner (3,871 packages) |
| | `ImageCore` / `ImageWrapper` | 5.6% | Delta decode & PNG/JPEG thumbnails; BCn/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 5.2% | Win32 window, raw mouse, DPI, UTF-16 & clipboard |
| | `InputCore` / `EnhancedInput` | 6.4% | `EnhancedInput` triggers/modifiers & `PlayerInput` |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 8.4% | D3D12 deferred, DXR 1.1 BLAS/TLAS, PP effects & `DumpGPU` |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 2.3% | Material HLSL translator, DXC & BLAKE3 shader cache |
| | `RenderCore` | 5.2% | Branded `'graph` RDG, `DumpGPU`, `HZB` & `FGlobalShader` |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 14.5% | GBuffer, `RectLight`/IES, Decals, `CustomDepth` & full M1.4 PP |
| | Static/Skeletal Render Geometry & Textures | 5.3% | `StaticMesh`, `Landscape`, `ProceduralMesh` & LongLat cubes |
| | Material Graph & Material Compilation | 7.1% | `MID` overrides, POM, PivotPainter, Subsurface, Decals & Paper2D |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 2.4% | `SkyAtmosphere`, auto-exposure & CSM; VSM/TSR pending |
| | **Nanite** | 3.5% | `MeshSimplifier`, `ClusterDAG`, `GraphPartitioner` & encoding |
| | **Lumen** | 26.0% | Surface Cache, RDG radiosity, HWRT, GDF & settled reflections |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` + `UMG` | 15.7% | FreeType2/NanoSVG UI, PostBufferBlur, WidgetComponent & UMG |
| | `LevelEditor` + `UnrealEd` | 11.9% | Home screen, menus, details, PIE, viewports & Undo |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 13.8% | Details view, Content Drawer, Output Log & Outliner |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 2.9% | `Persona`, `SkeletonEditor` & D3D12 asset previews |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 1.9% | `Level`/WP, Volumes, AudioVolume/Attenuation, Paper2D & Curves |
| | `Launch` (UnrealGame) | 2.0% | `LaunchEngineLoop` character spawn, input & anim |
| | **Blueprint VM / Kismet** | 8.3% | Level Blueprints, delegates, events, timelines & timers |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 24.5% | 100% `MovieScene`/`AIModule`/`NavSystem`, PIE & UMG HUDs |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 26.8% | 1:1 GBF/PGS/FEM/Levelset FMM/cloth/softs, BVH, GJK/EPA & CCD |
| | Animation / `SkeletalMesh` / `ControlRig` | 38.5% | 100% `PBIK`/`RigVM`/`ControlRig` IK, `AnimInstance` & BlendSpace |
| | Niagara & Cascade (VFX) | 89.0% | 1:1 `VectorVM`, Niagara runtime/25 stateless modules & Cascade |
| | Audio / MetaSounds | 52.0% | `SignalProcessing`, `AudioMixer`/Quartz & Attenuation/Reverb |
| **Total** | **UE-Rust Overall** | **~15.66%** | **440.8k engine LOC (511.5k total)**; M1.1–1.5 done, M1.6 active |
