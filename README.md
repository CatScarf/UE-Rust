# UE-Rust

A Rust rewrite of **Unreal Engine 6 (latest `ue6-main` development branch)** targeting 1:1 structural and naming parity, full subsystem fidelity — including **Lumen**, **Nanite**, **MegaLights**, and **Verse** — Rust-native build tooling (`ubt`), a 1:1 UE-style Slate editor, and direct execution of unmodified non-C++ Unreal Engine sample projects.

For architecture rules, build/test/launch workflows, coding standards, and contribution guidelines, see [AGENTS.md](AGENTS.md). Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).

| Category | Module | Progress | Summary |
| --- | --- | :---: | --- |
| Build & Project Infrastructure | `UnrealBuildTool` (`ubt`) | 5.0% | `build`, `test`, `verify`, `launch`, `codegen`, `visual-diff`, and `inspect` workflows operational |
| | `Projects` (`.uproject` / `.uplugin`) | 8.0% | `.uproject` and template project parsing implemented; `.uplugin` and plugin graph pending |
| | `ConfigCacheIni` (`.ini`) | 4.0% | Basic INI hierarchy reading and path resolution implemented |
| | UHT Reflection Codegen (`codegen`) | 1.0% | Minimal actor schema export implemented; full reflection codegen pending |
| | UAT / Cook / Pak / IoStore | 0.0% | Not started |
| Core Runtime & Native Assets | `Core` | 0.5% | Basic math, `FArchive`, `Base64`, thumbnails implemented; full containers/TaskGraph/HAL pending |
| | `CoreUObject` | 1.0% | Package summary, `ObjectResource`, `PropertyTag`, and `SavePackage2` basics; full `UObject` graph & GC pending |
| | `AssetRegistry` | 3.0% | Native `.uasset`/`.umap` package scanning implemented; `AssetRegistry.bin` & dependency graph pending |
| | `ImageWrapper` | 5.0% | Embedded PNG/JPEG thumbnail decoding implemented; BCn/ASTC/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 3.5% | Native Win32 window, DPI handling, mouse capture, keyboard and UTF-16 character input |
| | `InputCore` / `EnhancedInput` | 0.0% | Not started |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 0.8% | Native DXGI flip chain, D3D12 queues, fences, barriers, and readback; Bindless/PSO/RTAS pending |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 0.5% | Windows SDK DXC compiling `.usf`/`.ush` shaders; full preprocessor/permutations/DDC pending |
| | `RenderCore` | 0.5% | Minimal `GlobalShader`, `VertexFactory`, and parameter structs; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 0.2% | Analytic boxes, collision triangles, and directional shadows; deferred/PBR/post-processing pending |
| | Static/Skeletal Render Geometry & Textures | 0.0% | Not started (viewport currently renders simple collision geometry) |
| | Material Graph & Material Compilation | 0.0% | Not started |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 0.0% | Not started |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 0.0% | Not started |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` | 2.5% | GDI glyph cache, canvas, buttons, tab stacks, splitters and a Unicode search box |
| | `LevelEditor` + `UnrealEd` | 3.0% | 3D viewport, picking, axis drag, three resizable dock wells, tab grouping and layout reset |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 3.5% | Multi-row native thumbnail grid, name/path/class search, dockable Outliner and Details |
| | Dedicated Asset Editors (Material / BP / Anim) | 0.0% | Not started |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 0.5% | Native World Partition actor descriptors, transforms, and bounds; component lifecycle & Tick pending |
| | **Blueprint VM / Kismet** | 0.0% | Not started |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 0.0% | Not started |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 0.3% | `BodySetup`, `BoxElem`, and `ConvexElem` geometry decoding; dynamics & character movement pending |
| | Animation / `SkeletalMesh` / `ControlRig` | 0.0% | Not started |
| | Niagara (VFX) | 0.0% | Not started |
| | Audio / MetaSounds | 0.0% | Not started |
| **Total** | **UE-Rust Overall** | **~0.2%** | 68 engine source files / 8,337 lines across Rust and HLSL, with live D3D12 project inspection and dockable panels |
