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
| | `CoreUObject` | 2.4% | Package tables, `PackageName`, `UFunction`/`FField` exports, Kismet VM (`Script`/`ScriptCore`/`ScriptArray`/`PropertyStruct`), property tags and bulk data |
| | `CoreUObjectMacros` (Proc-Macro Reflection) | 1.0% | Isolated UClass and UStruct derives with safe typed property accessors |
| | `AssetRegistry` | 3.0% | Native `.uasset`/`.umap` package scanning implemented; `AssetRegistry.bin` & dependency graph pending |
| | `ImageWrapper` | 5.0% | Embedded PNG/JPEG thumbnail decoding implemented; BCn/ASTC/HDR pending |
| Platform, Input & Windowing | `ApplicationCore` | 5.2% | Borderless resizable Win32 window, `WindowsMessageInputDevice` raw mouse packets (`WM_INPUT`), DPI, double-click, capture, UTF-16 input and Unicode clipboard |
| | `InputCore` / `EnhancedInput` | 4.2% | `Runtime/InputCore` (`WindowsPlatformInput`, side-specific modifiers/wheel) + `Plugins/EnhancedInput` (cross-package contexts, triggers, modifiers, subsystems & Blueprint dispatch) |
| RHI & Shader Foundation | `RHI` + `D3D12RHI` | 3.6% | Hardware D3D12 `BasePass` GBuffer + shared reversed-Z depth (`D3D12BasePass`, `D3D12RenderTarget`, `D3D12Resolve`), indexed `D3D12Wireframe`, `D3D12HitProxy`, `D3D12SimpleElements`, `D3D12TextureCopy`/`Transfer`, `D3D12Adapter`, `D3D12UAV` and `D3D12Query` |
| | `ShaderCompilerCommon` + `ShaderFormatD3D` + `Shaders` | 1.9% | In-memory DXC includes & `ShaderMinifier` compiling mounted UE 6 BRDF, Gamma, wide resolve VS, ClearPS & UAV clears, plus material-graph permutations & BLAKE3 cache |
| | `RenderCore` | 0.8% | Permutation-keyed global shader map (`FGlobalShader`), external ClearPS/UAV clears, fullscreen vertex factory and root parameters; RDG pending |
| | `VulkanRHI` | 0.0% | Not started |
| Renderer & Next-Gen Graphics | `Renderer` (Base Scene & Shadows) | 3.0% | Hardware D3D12 `BasePassRendering` opaque GBuffer + reversed depth, indexed wireframe, depth-tested `HitProxyRendering` & frustum marquee select, conservative tile culling, `SceneViewState`, self-shadows and ACES |
| | Static/Skeletal Render Geometry & Textures | 1.6% | Native StaticMesh & `SkeletalMeshLODModel` decoding, `SkinnedMeshCPUSkinning`, vertex normals, UV0 gradients, `TextureCompressor` mip chains and Kraken RLE/Huffman decoding |
| | Material Graph & Material Compilation | 2.0% | Compiles native UE 6 BaseColor/Specular/Roughness/Metallic/Normal/PixelDepth/OneMinus graphs into cached DXC permutations with legacy identity & default resolution |
| | Virtual Shadow Maps (VSM) / Sky / TSR | 0.8% | `SkyAtmosphere` single scattering, `ExponentialHeightFog`, `SkyLight` SH capture and ACES filmic tone mapping; VSM and TSR pending |
| | **Nanite** | 0.0% | Not started |
| | **Lumen** | 1.8% | D3D12 compute `LumenScreenProbeGather` diffuse GI bounce, `LumenScreenProbeFiltering` directional radiance & rough specular environment lighting, and sky visibility tracing |
| | **MegaLights** | 0.0% | Not started |
| Slate UI & Editor | `SlateCore` + `Slate` + `SlateRHIRenderer` | 12.1% | `SlateRHIResourceManager` GPU texture previews, `SMenuBuilder` searchable menus, dockable `SOutputLogView`, resizable `SWidgetDrawer`, `SNumericEntryBox`, `SlateCachedElementData`, `FCompositeFont` and `FAppStyle` SVGs |
| | `LevelEditor` + `UnrealEd` | 11.9% | Full `SHomeScreen` sidebar/project creation/startup prefs, searchable `LevelEditorMenu`, `SActorDetails`, Play In Editor (`PlayLevel`), `EditorActorFolders`, 1/2/3/4-pane viewports and Undo/Redo |
| | `SceneOutliner` / `PropertyEditor` / `ContentBrowser` | 13.8% | `SDetailsViewBase` section pills/transform channels/reset arrows & `SPropertyEditorAsset` thumbnails, full Content Drawer source groups/toolbar/import, dockable Output Log and Outliner folders |
| | Dedicated Asset Editors (Material / Texture / BP / Anim) | 2.9% | `Persona`, `SkeletonEditor` & `EditorWidgets` (`STransportControl`, `SAnimNotifyPanel`, `AnimBlueprintPreview`, D3D12 `SkeletalMeshPreview`, `SBlendSpaceGridWidget`), D3D12 `STextureEditorViewport` & material previews |
| World, Gameplay & Scripting | `Engine` (`World` / `Actor` / `WorldPartition`) | 1.2% | Native World Partition actors, `PostProcessVolume` per-camera blending, `DirectionalLight`, `PointLight`/`SpotLight`, `SkyAtmosphere`, `ExponentialHeightFog` and `SkyLight` |
| | `Launch` (UnrealGame) | 1.2% | Spawns project `Character` at `PlayerStart` and drives live D3D12 game viewport from executed Blueprint & Enhanced Input events (`LaunchPlayer`) |
| | **Blueprint VM / Kismet** | 4.2% | Executes UE 6 Kismet bytecode (`ScriptCore`/`ScriptArray`/`PropertyStruct`), `KismetArrayLibrary`, `KismetMathLibrary`, `KismetSystemLibrary`, `LatentActionManager` tick delays, spatial pins & inherited event graphs |
| | **Verse** | 0.0% | Not started |
| | Gameplay Framework (`GameMode` / `Pawn` / PIE) | 3.3% | Live PIE (`PlayLevel`: Play/Pause/Step/Stop, `F8`, `Alt+S`, `Shift+F1`), shared raw-mouse `FSceneViewport`, `AWorldSettings` map mode/gravity, `ACharacter` step-up/held-jump/crouch & Chaos movement |
| Physics, Animation, VFX & Audio | **Chaos Physics** | 0.9% | `Experimental/Chaos` crate (`GJK` capsule sweep, `TriangleMeshImplicitObject` BVH queries), `BodySetup`, `BoxElem` and `ConvexElem`; rigid-body dynamics pending |
| | Animation / `SkeletalMesh` / `ControlRig` | 7.2% | `AnimBlueprintGeneratedClass` state machines driven by Blueprint events & `ExposedValueHandler` property access (`AnimInstance`/`AnimInstanceProxy`/`AnimNode_StateMachine`), `SkeletalMesh` D3D12 preview, `AnimSequence`/`MovieScene`, `BlendSpace`/`1D`/`AimOffset` & `AnimSync`; ControlRig pending |
| | Niagara (VFX) | 0.0% | Not started |
| | Audio / MetaSounds | 0.0% | Not started |
| **Total** | **UE-Rust Overall** | **~1.58%** | 279 engine source files / 66,145 lines across Rust and HLSL, with Blueprint-driven `AnimInstance` state machines & `ExposedValueHandler`, D3D12 skinned previews, `BlendSpace`/`AimOffset`, hardware GBuffer BasePass, Blueprint VM and Chaos PIE/runtime |
