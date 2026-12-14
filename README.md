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
| | `ConfigCacheIni` (`.ini`) | 4.5% | INI hierarchy, editor startup, runtime default map and per-project editor settings persistence |
| | UAT / Cook / Pak / IoStore / Zen | 0.6% | `Developer/Zen` (`ZenServerInterface`) off-thread local Zen service & data directory verification; UAT/Cook/Pak/IoStore pending |
| Core Runtime & Native Assets | `Core` | 1.2% | Math, `BasicMathExpressionEvaluator`, `SHMath`, `CompactBinary`, archives, compressed buffers, OS culture, `FText` and `.locres` tables |
| | `CoreUObject` | 1.4% | Package tables, `PackageName` mount resolution, property tags, editor bulk data, trailer payloads and typed field access |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | Isolated UClass and UStruct derives with safe typed property accessors |
| | `AssetRegistry` | 3.0% | Native `.uasset`/`.umap` package scanning implemented; `AssetRegistry.bin` & dependency graph pending |
| | `ImageWrapper` | 5.0% | Embedded PNG/JPEG thumbnail decoding implemented; BCn/ASTC/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 4.3% | Native Win32 window, DPI handling, double-click routing, mouse capture, keyboard, UTF-16 input and Unicode clipboard (`WindowsPlatformApplicationMisc`) |
| | `InputCore` / `EnhancedInput` | 0.0% | Not started |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 1.5% | DXGI flip chain, compute/graphics PSOs, offscreen scene textures, staged `D3D12Buffer` uploads, fenced `D3D12Query` GPU timestamps, queues, fences and barriers |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 1.2% | DXC virtual includes, translated material-graph DXC permutations, external UE 6 ClearPS and BLAKE3 content-checked cache |
| | `RenderCore` | 0.6% | Global shader map with external clear, fullscreen vertex factory and root parameters; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 2.0% | `SceneViewState` cached masks/sky/SH, angle-biased self-shadows, retained GPU mesh uploads, frustum shadow-caster culling, D3D12 compute scaling, `stat unit` HUD and exposure-first ACES |
| | Static/Skeletal Render Geometry & Textures | 0.9% | Native mesh positions, interpolated vertex normals, UV0 gradients, `TextureCompressor` linear mip chains, indexed material slots and Kraken RLE/Huffman decoding |
| | Material Graph & Material Compilation | 2.0% | Compiles native UE 6 BaseColor/Specular/Roughness/Metallic/Normal/PixelDepth/OneMinus graphs into cached DXC permutations with legacy identity & default resolution |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 0.8% | `SkyAtmosphere` single scattering, `ExponentialHeightFog`, `SkyLight` SH capture and ACES filmic tone mapping; VSM and TSR pending |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 1.8% | D3D12 compute `LumenScreenProbeGather` diffuse GI bounce, `LumenScreenProbeFiltering` directional radiance & rough specular environment lighting, and sky visibility tracing |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` | 9.5% | `FCompositeFont` middle ellipsis, `FAppStyle` SVGs & nine-slice brushes, `SExpanderArrow`, `SPopUpErrorText`, `SComboButton`, `SInlineEditableTextBlock`, `SSpinBox`, `SToolTip`, `SWindow`, `STreeView` and `SHeaderRow` |
| | `LevelEditor` + `UnrealEd` | 9.9% | Transactional `EditorActorFolders`, Outliner double-click framing, 1/2/3/4-pane linked ortho viewports, `ArrowComponent`/`CapsuleComponent` wires, Undo/Redo, `stat unit` HUD, `MainFrame` and snapping |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 9.0% | Transactional actor folders with validated inline rename & `SExpanderArrow` recursive toggles, `F2` rename, `SDetailNameArea` pinning, `SSpinBox` math transforms, `STreeView`, `SHeaderRow` and Content Browser sync |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 0.2% | Compact material previews, per-pixel sphere shading and native PNG channel inspection |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 0.7% | Native World Partition actors, transforms, `DirectionalLight`, `SkyAtmosphere`, `ExponentialHeightFog`, `SkyLight` and `FPostProcessSettings` |
| | `Launch` (UnrealGame) | 0.3% | Native project map startup and an interactive D3D12 viewport; gameplay pending |
| | **Blueprint VM / Kismet** | 0.0% | Not started |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 0.0% | Not started |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 0.3% | `BodySetup`, `BoxElem`, and `ConvexElem` geometry decoding; dynamics & character movement pending |
| | Animation / `SkeletalMesh` / `ControlRig` | 0.0% | Not started |
| | Niagara (VFX) | 0.0% | Not started |
| | Audio / MetaSounds | 0.0% | Not started |
| **Total** | **UE-Rust Overall** | **~0.62%** | 177 engine source files / 36,162 lines across Rust and HLSL, with DXC-compiled PBR material graphs (BaseColor/Specular/Roughness/Metallic/Normal), Lumen probes, transactional actor folders and Starship Slate UI |
