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
| Build & Project Infrastructure | `UnrealBuildTool` (`ubt`) | 5.4% | Timed Release verification, linker detection, editor and runtime launch, visual diff and inspection |
| | `Projects` (`.uproject` / `.uplugin`) | 8.0% | `.uproject` and template project parsing implemented; `.uplugin` and plugin graph pending |
| | `ConfigCacheIni` (`.ini`) | 4.1% | INI hierarchy, editor startup and runtime default map selection |
| | UAT / Cook / Pak / IoStore | 0.0% | Not started |
| Core Runtime & Native Assets | `Core` | 0.8% | Math, archives, compressed buffers, OS culture, FText and native localization tables |
| | `CoreUObject` | 1.3% | Package tables, property tags, editor bulk data, trailer payloads and typed field access |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | Isolated UClass and UStruct derives with safe typed property accessors |
| | `AssetRegistry` | 3.0% | Native `.uasset`/`.umap` package scanning implemented; `AssetRegistry.bin` & dependency graph pending |
| | `ImageWrapper` | 5.0% | Embedded PNG/JPEG thumbnail decoding implemented; BCn/ASTC/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 3.5% | Native Win32 window, DPI handling, mouse capture, keyboard and UTF-16 character input |
| | `InputCore` / `EnhancedInput` | 0.0% | Not started |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 0.9% | DXGI flip chain, native PSOs, queues, fences, barriers and verified visibility clear readback |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 0.8% | DXC virtual includes, external UE 6 ClearPS permutation and content-checked shader cache |
| | `RenderCore` | 0.6% | Global shader map with external clear, fullscreen vertex factory and root parameters; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 0.6% | Stackless triangle traversal, perspective and parallel rays, GGX lighting and map-driven directional shadows |
| | Static/Skeletal Render Geometry & Textures | 0.4% | Native mesh positions, corner UVs, indexed material slots and Kraken RLE and Huffman decoding |
| | Material Graph & Material Compilation | 0.3% | Native function calls, static branches, projected PNG samples and per-pixel base color |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 0.0% | Not started |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 0.0% | Not started |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` | 3.3% | DPI-aware input, CJK glyphs, localized controls, vector icons, docking, splitters and Unicode search |
| | `LevelEditor` + `UnrealEd` | 3.9% | Saved perspective cameras, native project geometry, Output Log, seven projections and axis drag |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 4.9% | Actor folders, subtree visibility, attachment hierarchy, scoped search, thumbnails and mesh details |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 0.2% | Compact material previews, per-pixel sphere shading and native PNG channel inspection |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 0.5% | Native World Partition actor descriptors, transforms, and bounds; component lifecycle & Tick pending |
| | `Launch` (UnrealGame) | 0.3% | Native project map startup and an interactive D3D12 viewport; gameplay pending |
| | **Blueprint VM / Kismet** | 0.0% | Not started |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 0.0% | Not started |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 0.3% | `BodySetup`, `BoxElem`, and `ConvexElem` geometry decoding; dynamics & character movement pending |
| | Animation / `SkeletalMesh` / `ControlRig` | 0.0% | Not started |
| | Niagara (VFX) | 0.0% | Not started |
| | Audio / MetaSounds | 0.0% | Not started |
| **Total** | **UE-Rust Overall** | **~0.2%** | 114 engine source files / 17,250 lines across Rust and HLSL, with a standalone TP_FirstPersonBP scene viewer |
