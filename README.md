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
| Core Runtime & Native Assets | `Core` | 1.2% | Math, `BasicMathExpressionEvaluator`, `SHMath`, `CompactBinary`, archives, compressed buffers, OS culture, `FText` and `.locres` tables |
| | `CoreUObject` | 1.8% | Package tables, `PackageName`, `UFunction`/`FField` exports, Kismet bytecode decoder & VM (`Script`/`ScriptCore`), property tags and bulk data |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | Isolated UClass and UStruct derives with safe typed property accessors |
| | `AssetRegistry` | 3.0% | Native `.uasset`/`.umap` package scanning implemented; `AssetRegistry.bin` & dependency graph pending |
| | `ImageWrapper` | 5.0% | Embedded PNG/JPEG thumbnail decoding implemented; BCn/ASTC/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 5.2% | Borderless resizable Win32 window, `WindowsMessageInputDevice` raw mouse packets (`WM_INPUT`), DPI, double-click, capture, UTF-16 input and Unicode clipboard |
| | `InputCore` / `EnhancedInput` | 4.2% | `Runtime/InputCore` (`WindowsPlatformInput`, side-specific modifiers/wheel) + `Plugins/EnhancedInput` (cross-package contexts, triggers, modifiers, subsystems & Blueprint dispatch) |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 2.1% | High-performance `D3D12Adapter`, `D3D12Texture`, `D3D12UAV` compute clear dispatch, dirty-page `D3D12Buffer` uploads (~2us), `D3D12Query` timestamps and DXGI flip chain |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 1.9% | In-memory DXC includes & `ShaderMinifier` compiling mounted UE 6 BRDF, Gamma, wide resolve VS, ClearPS & UAV clears, plus material-graph permutations & BLAKE3 cache |
| | `RenderCore` | 0.8% | Permutation-keyed global shader map (`FGlobalShader`), external ClearPS/UAV clears, fullscreen vertex factory and root parameters; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 2.2% | Conservative projected-silhouette tile culling, `SceneViewState` caches, angle-biased self-shadows, retained GPU uploads, D3D12 compute scaling, `stat unit` HUD and exposure-first ACES |
| | Static/Skeletal Render Geometry & Textures | 0.9% | Native mesh positions, interpolated vertex normals, UV0 gradients, `TextureCompressor` linear mip chains, indexed material slots and Kraken RLE/Huffman decoding |
| | Material Graph & Material Compilation | 2.0% | Compiles native UE 6 BaseColor/Specular/Roughness/Metallic/Normal/PixelDepth/OneMinus graphs into cached DXC permutations with legacy identity & default resolution |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 0.8% | `SkyAtmosphere` single scattering, `ExponentialHeightFog`, `SkyLight` SH capture and ACES filmic tone mapping; VSM and TSR pending |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 1.8% | D3D12 compute `LumenScreenProbeGather` diffuse GI bounce, `LumenScreenProbeFiltering` directional radiance & rough specular environment lighting, and sky visibility tracing |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` | 10.8% | Resizable `SWidgetDrawer` (Content/Output Log drawers), Starship `SNumericEntryBox`, localized dock/status/toolbar legends, region-bounded `SlateCachedElementData`, `FCompositeFont` and `FAppStyle` SVGs |
| | `LevelEditor` + `UnrealEd` | 10.6% | Play In Editor (`PlayLevel`: Play/Pause/Step/Stop, `F8` Eject/Possess, `Alt+S` Simulate), synchronized maximize chrome, transactional `EditorActorFolders`, 1/2/3/4-pane viewports, Undo/Redo and `stat unit` |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 12.6% | Content Browser source groups (`Favorites`/`Collections`), `+ Add`/`Import`/`Save All`/breadcrumbs & asset filters (`ContentBrowserMenus`, `ContentBrowserConfig`), `SPropertyEditorAsset` thumbnails, `SceneComponent` mobility and `SDetailNameArea` |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 0.2% | Compact material previews, per-pixel sphere shading and native PNG channel inspection |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 1.2% | Native World Partition actors, `PostProcessVolume` per-camera blending, `DirectionalLight`, `PointLight`/`SpotLight`, `SkyAtmosphere`, `ExponentialHeightFog` and `SkyLight` |
| | `Launch` (UnrealGame) | 1.2% | Spawns project `Character` at `PlayerStart` and drives live D3D12 game viewport from executed Blueprint & Enhanced Input events (`LaunchPlayer`) |
| | **Blueprint VM / Kismet** | 2.6% | Loads `UFunction`/`FField`, resolves Blueprint superclass inheritance & cross-package startup graphs, disassembles & executes persistent Kismet bytecode directly from UE 6 `.uasset` packages |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 3.3% | Live PIE (`PlayLevel`: Play/Pause/Step/Stop, `F8`, `Alt+S`, `Shift+F1`), shared raw-mouse `FSceneViewport`, `AWorldSettings` map mode/gravity, `ACharacter` step-up/held-jump/crouch & Chaos movement |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 0.9% | `Experimental/Chaos` crate (`GJK` capsule sweep, `TriangleMeshImplicitObject` BVH queries), `BodySetup`, `BoxElem` and `ConvexElem`; rigid-body dynamics pending |
| | Animation / `SkeletalMesh` / `ControlRig` | 0.0% | Not started |
| | Niagara (VFX) | 0.0% | Not started |
| | Audio / MetaSounds | 0.0% | Not started |
| **Total** | **UE-Rust Overall** | **~1.02%** | 219 engine source files / 48,886 lines across Rust and HLSL, with full Starship Content Drawer & Details asset/mobility views, UE 6 DefaultLit/BRDF/Gamma DXC, Blueprint VM, `InputCore` + `EnhancedInput` and Chaos PIE/runtime |
