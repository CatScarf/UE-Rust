# UE 6 to UE-Rust Structure Mapping

This document tracks any path adaptation or module-to-crate split required by Rust/Cargo compilation constraints or fast compile-time engineering while preserving 1:1 traceability to Unreal Engine 6 (`ue6-main`).

## Rules

- Default rule: mirror `Engine/Source/<Category>/<Module>/...` directly 1:1 with UE 6 (`ue6-main`), preserving file and directory organization without arbitrary splits.
- When Rust/Cargo compilation rules require an adaptation, or when splitting a large UE module into smaller sub-crates is needed to keep compile times fast, keep the original UE path clearly recognizable and log the mapping below.

## Mapping Table

| UE 6 Path | UE-Rust Path | Reason | Notes |
| --- | --- | --- | --- |
| `Engine/Source/<Category>/<Module>/<Module>.Build.cs` | Same module directory, `Cargo.toml` | Cargo package declarations | Explicit library and binary paths keep sources in their UE directories. |
| `Programs/UnrealBuildTool/UnrealBuildTool.cs`, `Modes/IToolMode.cs` | Corresponding `.rs` files | Cargo binary and library roots | Modes are shared with the external test harness. |
| `Programs/UnrealBuildTool/Modes/BuildMode.cs`, `TestMode.cs` | Same stems under `Modes/` | Rust implementations | Rust-only source checks and PNG comparison live in `System/Audit.rs` and `Modes/VisualDiff.rs`. |
| `Runtime/Core/Public/Math/IntRect.h`, `IntPoint.h` | Same stems in `Public/Math/` | Rust module declarations | The rectangle module re-exports the point type. |
| `Runtime/CoreUObject/Public/UObject/ObjectMacros.h` | `Runtime/CoreUObject/Public/UObject/ObjectMacros.rs` | Rust module exports | Exposes runtime descriptors independently of the derive crate. |
| `Runtime/Engine/Classes/Engine/World.h`, `Classes/GameFramework/Actor.h` | Same stems under `Classes/` | Type definitions | The world crate re-exports its actor. |
| `Runtime/{ApplicationCore,RHI,SlateCore,Slate,SlateRHIRenderer}` | Same relative module and source paths with `.rs` extensions | Rust module roots | WindowsWindow, RHI, DrawElements, SCanvas and SlateRHIRenderer. |
| `Editor/{LevelEditor,SceneOutliner,PropertyEditor,ContentBrowser,UnrealEd}` | Corresponding `Private/*.rs` files | Cargo crate roots | SLevelEditor, LevelEditorToolBar, SLevelViewport, SSceneOutliner, SDetailsView, SContentBrowser and UnrealEdEngine. |
| `Runtime/ApplicationCore/Private/Windows/WindowsApplication.cpp` | Same directory, `WindowsApplication.rs` | Win32 crate root | Owns the message pump and imports WindowsWindow. |
| `Runtime/D3D12RHI/Private/{D3D12RHI,D3D12Commands,D3D12Viewport}.cpp` | Matching `.rs` files | Native backend crate | COM ownership, resource transitions, synchronization and DXGI presentation. |
| `Runtime/SlateCore/Private/Fonts/SlateFontRenderer.cpp` | Same stem with `.rs` | Platform glyph access | Win32 grayscale masks are cached by SlateRHIRenderer. |
| `Runtime/RenderCore/Public/{GlobalShader,ShaderCore,ShaderParameterStruct,VertexFactory}.h` | Matching `.rs` files | RenderCore crate | Shared by the renderer and the build tool without a graphics device dependency. |
| `Runtime/Engine/Public/SceneView.h`, `Runtime/Renderer/Private/SceneRendering.cpp` | Same relative paths with `.rs` | Camera and frame submission | Camera basis and picking are independent of platform bindings. |
| `Developer/ShaderCompilerCommon/Private/ShaderCompilerCommon.cpp`, `Developer/Windows/ShaderFormatD3D/Private/D3DShaderCompiler.cpp` | Matching `.rs` files | DXC build integration | Shader metadata and compiler code have no window dependency. |
| `Engine/Shaders/Private/RayTracing/{RayTracingCommon.ush,RayTracingDebug.usf}` | Same paths | Native HLSL sources | Diagnostic analytic boxes and stackless triangle traversal. |
| `Runtime/Core/Public/Serialization/Archive.h`, `Runtime/Core/Private/Misc/{ConfigCacheIni,ObjectThumbnail}.cpp` | Matching Rust stems under Core | Core module exports | Bounded archive, configuration layer and thumbnail data. |
| `Runtime/CoreUObject/Private/UObject/{PackageFileSummary,ObjectResource,PackageTrailer,SavePackage2}.cpp` | Matching Rust stems under CoreUObject | Separate format readers and writer | The existing crate root exposes these modules. |
| `Runtime/{Projects/Private/ProjectDescriptor,AssetRegistry/Private/AssetRegistry,ImageWrapper/Private/ImageWrapperModule}.cpp` | Matching paths with `.rs` extension | Separate crates | Descriptor JSON, package indexing and thumbnail decoding remain independent of the editor window. |
| `Programs/UnrealBuildTool/Modes/QueryMode.cs` | Same path with `.rs` extension | UBT query dispatch | The inspect command exposes native file checks and save-as operations. |
| `Runtime/Core/Private/Misc/Base64.cpp`, `Runtime/Core/Public/Math/TransformNonVectorized.h` | Matching Rust stems under Core | Shared primitive types | Standard Base64 and double-precision transforms used by descriptor readers. |
| `Runtime/AssetRegistry/Private/PackageReader.cpp` | Same path with `.rs` extension | Embedded registry reader | Object paths, classes and tag maps from the package header. |
| `Runtime/Engine/Private/WorldPartition/{WorldPartition,WorldPartitionActorDesc,WorldPartitionActorDescArchive}.cpp` | Matching Rust stems under WorldPartition | Engine submodules | Descriptor archive, custom version gates, relative bounds and attachment resolution. |
| `Runtime/CoreUObject/Private/UObject/PropertyTag.cpp` | Same path with `.rs` extension | Tagged serialization | Script properties, type names and selected legacy tags. |
| `Editor/GameProjectGeneration/Private/TemplateProjectDefs.cpp` | Same path with `.rs` extension | Template content | Resolve shared packs from TemplateDefs.ini. |
| `Runtime/Engine/Private/{StaticMesh,Components/StaticMeshComponent,PhysicsEngine/BodySetup}.cpp` | Matching Rust stems under Engine | Static mesh collision | Component imports and aggregate geometry from saved packages. |
| `Runtime/Engine/Classes/PhysicsEngine/{BoxElem,ConvexElem}.h` | Matching Rust stems under PhysicsEngine | Collision elements | Oriented boxes and indexed hulls. |
| `Runtime/Slate/Private/Framework/Docking/{TabManager,SDockingTabStack}.cpp` | Matching Rust stems in Framework/Docking | Docking state and tab strips | Stack membership, tab visibility, selection, insertion and header painting. |
| `Runtime/Slate/Private/Widgets/{Layout/SSplitter,Input/SSearchBox}.cpp` | Matching Rust stems in Widgets | Reusable Slate controls | Split geometry, hit regions and Unicode search editing. |
| `Editor/LevelEditor/Private/LevelEditor.cpp` | Same path with `.rs` extension | Level editor layout | Three panel wells, drop previews and resize gestures for SLevelEditor. |
| `Runtime/Core/Private/Compression/CompressedBuffer.cpp` | Same path with `.rs` extension | Compressed payloads | Network-order headers, block ranges, header CRC and content digest verification. |
| `Runtime/OodleDataCompression/Sdks/2.9.16/src` | `Runtime/OodleDataCompression/Sdks/2.9.16/src/oodle2/core/{newlz,newlz_offsets,newlz_arrays,newlz_arrays_huff,newlz_arrays_rle}.rs` | Cargo module paths mirror the archived module layout | Independent safe Rust implementation of a Kraken packet subset. No SDK files, binary codec or build-time extraction. |
| `Runtime/MeshDescription/Private/{MeshDescription,MeshAttributeArray}.cpp` | Matching Rust stems under MeshDescription | Independent runtime crate | Dense element maps and checked attribute channels. |
| `Runtime/SlateCore/Private/Styling/StyleColors.cpp` | Same path with `.rs` extension | FStyleColors | Central sRGB palette for the active dark theme. |
| `Runtime/Slate/Private/Framework/MultiBox/SToolBarButtonBlock.cpp` | Same path with `.rs` extension | Toolbar button drawing on SCanvas | Original vector icons, hover and menu affordances. |
| `Runtime/Engine/Classes/Engine/EngineBaseTypes.h` | Matching Rust stem under Classes/Engine | EViewModeIndex | Supported display modes use the native numeric indices. |
| `Editor/ContentBrowser/Private/{HistoryManager,SPathView,SAssetView}.cpp` | Matching Rust stems under ContentBrowser/Private | Path navigation and asset filtering | SContentBrowser coordinates the path tree, visits, search and tile grid. |
| `Runtime/RenderAssets/{Private/Materials/MaterialInstance.cpp,Public/Materials/MaterialParameters.h}` | Matching Rust stems under RenderAssets | RenderAssets crate | Child-first parameter resolution, native identity and typed override arrays. |
| `Runtime/Engine/Private/Materials/MaterialExpressionIO.cpp` | Same path with `.rs` extension | Engine input resolution | Tagged graph references, direct parameter links and scalar or linear color constants. |
| `Runtime/Engine/Classes/Engine/StaticMesh.h` | Matching Rust stem in Classes/Engine | FStaticMaterial | Slot names, interface imports and component overrides. |
| `Editor/MaterialEditor/Private/{MaterialInstanceEditor,SMaterialEditorViewport}.cpp` | Matching Rust stems in MaterialEditor/Private | MaterialEditor crate | Docked material inspection, local adjustments and preview light. |
| `Engine/Shaders/Private/{BRDF,MaterialTemplate}.ush` | Same virtual shader paths | Shader includes | Original Rust-engine HLSL for GGX shading and the material preview sphere. |
| `Programs/UnrealBuildTool/{UnrealBuildTool,Modes/IToolMode}.cs` | `Programs/UnrealBuildTool/{UnrealBuildTool.rs,Modes/{Cargo.toml,ModeRunner.rs,IToolMode.rs}}` | ubt and ubt-modes | The small bootstrap selects the linker before Cargo resolves shared Rust dependencies. A separate dispatch binary keeps the tool and tests on the same Release graph. |
| `Runtime/Launch/Private/{Launch,LaunchLoop}.cpp` | Matching Rust stems under Launch/Private | UnrealGame | Standalone project startup, game map selection, interactive D3D12 viewport and frame readback without editor dependencies. |
| `Developer/Windows/ShaderFormatD3D/Private/D3DShaderCompilerDXC.cpp` | Matching Rust stem | SDK compiler and virtual include handler | Loads DXC from the selected SDK and sends external source to the compiler in memory. |
| `Engine/Shaders/Private/HairStrands/HairStrandsVisibilityClearPS.usf` | External `/Engine/Private/HairStrands/HairStrandsVisibilityClearPS.usf` | FGlobalShader and FShaderMap | Mount-only floating-point permutation. D3D12Viewport binds the scalar and the independent visual suite checks native readback. |
| `Runtime/SlateCore/Public/Rendering/SlateLayoutTransform.h` | Matching Rust stem | FSlateLayoutTransform | Maps logical paint edges and physical pointer positions across DPI scales. |
| `Developer/OutputLog/Private/SOutputLog.cpp` | Matching Rust stem | SOutputLog | Collects bounded tracing output and paints the log drawer. |
| `Editor/StatusBar/Private/SStatusBar.cpp` | Matching Rust stem | SStatusBar | Routes drawer actions, history and editor command input. |
| `Runtime/Core/Private/Misc/Paths.cpp` | Matching Rust stem | FPaths | Shared engine content mount for game and editor. |
| `Runtime/CoreUObject/Private/Serialization/EditorBulkData.cpp` | Matching Rust stem | FEditorBulkData | Validates older local editor payloads by export and content ID. |
| `Runtime/CoreUObject/Public/UObject/Class.h` | Matching Rust stem | UStruct, UClass and FProperty | Static type descriptors and checked field access. |
| `Runtime/CoreUObject/Public/UObject/ObjectMacros.h` | `Runtime/CoreUObjectMacros/Private/ObjectMacros.rs` | Separate Cargo proc-macro crate | UClass and UStruct derives are compiled only for crates declaring reflected types. |
| `Runtime/GeometryCore/Public/Spatial/MeshAABBTree3.h` | Matching Rust stem | TMeshAABBTree3 | Spatial median partitions with preorder exits for diagnostic rendering. |
| `Runtime/Core/Private/Internationalization/{Internationalization,Culture,Text,TextLocalizationManager,TextLocalizationResource}.cpp` | Matching Rust stems | Core localization | System culture resolution, optimized native tables and source-checked FText lookup. |
| `Runtime/Engine/Private/ActorFolder.cpp` | Matching Rust stem | UActorFolder | Reads scoped external folder records, parent IDs and expansion flags. |
| `Editor/SceneOutliner/Private/ActorHierarchy.cpp` | Matching Rust stem | FActorHierarchy | Links folder and attachment rows to stable world indices. |
| `Runtime/RenderAssets/Private/Texture2D.cpp` | Matching Rust stem | UTexture2D | Exposes verified PNG sources for editor sprites through the compressed image carrier. |
| `Runtime/Engine/Private/Components/BillboardComponent.cpp` | Matching Rust stem | UBillboardComponent | Projects mounted actor sprites for SLevelViewport and rejects occluded pivots. |
| Runtime/Core/Private/Math/Color.cpp | Same Rust stem | FLinearColor | Packed sRGB and Planckian temperature conversion. |
| Runtime/Engine/Private/Components/DirectionalLightComponent.cpp | Same Rust stem | UDirectionalLightComponent | Partition light properties and linear irradiance. |
| `Editor/TextureEditor/Private/Widgets/STextureEditorViewport.cpp` | Matching Rust stem and Cargo library root | STextureEditorViewport | Fits a mounted texture in Details and selects channels through Slate draw elements. |
| `Developer/RenderCooker/Private/TextureSource.cpp` | `Runtime/RenderAssets/Private/Texture2D.rs` and `Runtime/ImageWrapper/Private/ImageWrapperModule.rs` | FTextureSource PNG decoding | The texture reader conveys the BGRA8 source flag to the existing PNG decoder. |
| `Runtime/Engine/Public/MaterialCompiler.h` | `Runtime/Engine/Public/MaterialCompiler.rs` | FMaterialCompiler | Binds native function pins and compiles the supported material subset for the diagnostic scene pass. |
| `Runtime/Engine/Public/MaterialShared.h` | `Runtime/Engine/Private/Materials/MaterialExpressionIO.rs` | FMaterialResource | Shares compiled expressions and uniform inputs between mesh instances and material previews. |
| `Runtime/Engine/Private/Components/{SkyAtmosphere,ExponentialHeightFog}Component.cpp` | `Runtime/Engine/Private/Components/{SkyAtmosphere,ExponentialHeightFog}Component.rs` | USkyAtmosphereComponent and UExponentialHeightFogComponent | Read native external actor roots through AActor and decode primary layer parameters. |
| `Runtime/Renderer/Private/SkyAtmosphereRendering.cpp` | `Runtime/Renderer/Private/SkyAtmosphereRendering.rs` | FSkyAtmosphereSceneProxy | Build a single-scattering table and integrate hemispheric radiance for the diagnostic scene pass. |
| `Runtime/Core/Public/Math/SHMath.h` | `Runtime/Core/Public/Math/SHMath.rs` | FSHVectorRGB3 | Projects diffuse lighting into nine real basis functions with cosine convolution. |
| `Runtime/Engine/Private/Components/SkyLightComponent.cpp` | `Runtime/Engine/Private/Components/SkyLightComponent.rs` | USkyLightComponent | Resolves capture settings and the lower hemisphere from native properties. |
| `Runtime/Engine/Private/Scene.cpp` | `Runtime/Engine/Private/Scene.rs` | FPostProcessSettings | Builds the exposure and film response table consumed by the diagnostic scene shader. |
| `Editor/EditorViewport/Private/{CameraController,EditorViewportCameraSpeedSettings}.cpp` | Matching Rust stems under `Editor/EditorViewport` | Dedicated viewport camera crate | Encapsulates flight velocity, camera speed settings and pan/orbit responsiveness. |
| `Runtime/Engine/Classes/Engine/BookMark.h` | `Runtime/Engine/Classes/Engine/BookMark.rs` | UBookMark | Reads and updates serialized `.umap` camera bookmark slots. |
| `Editor/UnrealEd/Private/{UnrealWidget,EditorTransaction}.cpp` | Matching Rust stems | FWidget and FEditorTransaction | Snapped transform manipulation and grouped undo/redo transaction history. |
| `Shaders/Private/PostProcessSelectionOutline.usf` | `Engine/Shaders/Private/PostProcessSelectionOutline.usf` | Selection silhouette helper | Draws selected-actor outline without tinting underlying mesh shading. |
| `Runtime/SlateCore/Private/Fonts/CompositeFont.cpp` | `Runtime/SlateCore/Private/Fonts/CompositeFont.rs` | FCompositeFont | Resolves external UE 6 `Roboto` and `DroidSansFallback` font faces via `fontdue` with system fallback. |
| `Runtime/SlateCore/Private/Styling/{AppStyle,SlateStyleSet}.cpp` | Matching Rust stems | FAppStyle and FSlateStyleSet | Mounts and rasterizes external UE 6 Starship `.svg` brushes via `resvg` with clean fallback. |
| `Runtime/SlateCore/Private/Widgets/{SBoxPanel,SOverlay}.cpp` | Matching Rust stems | SHorizontalBox, SVerticalBox, SOverlay | Declarative `ComputeDesiredSize` and `ArrangeChildren` layout containers. |
| `Runtime/Slate/Private/Widgets/Layout/{SBorder,SBox}.cpp` | Matching Rust stems | SBorder and SBox | Margin, padding and size-override layout wrappers. |
| `Runtime/Slate/Private/Framework/MultiBox/SMultiBoxWidget.cpp` | Matching Rust stem | SMultiBoxWidget | Arranges toolbar and menu blocks from measured style metrics. |
| `Runtime/Slate/Private/Framework/Docking/LayoutService.cpp` | Matching Rust stem | FLayoutService | Restores and persists native `DefaultLayout.ini` tab stacks and splitter coefficients. |
| `Runtime/Core/Private/Misc/ComparisonUtility.cpp` | Matching Rust stem | ComparisonUtility | Natural numeric string sorting for Scene Outliner sibling ordering. |
| `Runtime/Slate/Private/Widgets/Layout/SScrollBar.cpp` | Matching Rust stem | SScrollBar | Vertical scroll bar geometry, thumb sizing and captured pointer dragging. |
| `Runtime/Slate/Private/Widgets/Text/SlateTextBlockLayout.cpp` | Matching Rust stem | FSlateTextBlockLayout | Font-measured text wrapping, ellipsis and asset path truncation. |
| `Developer/ToolWidgets/Private/Filters/SFilterSearchBox.cpp` | Matching Rust stem under `Developer/ToolWidgets` | Dedicated ToolWidgets crate | Search filter history dropdown and enter-to-select-all matching actor routing. |
| `Editor/UnrealEd/Classes/Settings/LevelEditorViewportSettings.h` | `Editor/UnrealEd/Classes/Settings/LevelEditorViewportSettings.rs` | ULevelEditorViewportSettings | Layered viewport snap grids and persisted per-family rotation/translation increments. |
| `Editor/UnrealEd/Private/Subsystems/GridAlignmentSubsystem.cpp` | Matching Rust stem | UGridAlignmentSubsystem | Aligns viewport snap grids to picked actor transforms. |
| `Runtime/Slate/Private/Framework/MultiBox/SMenuEntryBlock.cpp` | Matching Rust stem | SMenuEntryBlock | Measures and paints Slate menu entries and nested submenus. |
| `Runtime/Slate/Private/Widgets/Input/SMenuAnchor.cpp` | Matching Rust stem | SMenuAnchor | Anchors popup and nested menus within the desktop work area. |
| `Runtime/D3D12RHI/Private/D3D12Buffer.cpp` | Matching Rust stem | FD3D12Buffer | Stages dynamic scene/upload shader buffers on D3D12 upload and default heaps. |
| `Runtime/Renderer/Private/RayTracing/RayTracingInstanceCulling.cpp` | Matching Rust stem | Per-tile instance culling | Culls primary ray instances per screen tile and bounds directional shadow receivers. |
| `Runtime/Engine/Public/ShowFlags.h` | `Runtime/Engine/Public/ShowFlags.rs` | FEngineShowFlags | Stores editor and Game View show flag sets swapped cleanly on toggle. |
| `Runtime/Engine/Private/LegacyScreenPercentageDriver.cpp` | Matching Rust stem | FLegacyScreenPercentageDriver | Resolves viewport screen percentage scaling from DPI, pixel budgets and explicit overrides. |
| `Shaders/Private/TonemapCommon.ush` | `Engine/Shaders/Private/TonemapCommon.ush` | Exposure-first ACES filmic helper | Applies scene exposure before ACES gamut expansion and blue correction. |
| `Shaders/Private/Lumen/{LumenScreenProbeGather,LumenScreenProbeFiltering}.usf` | Matching shader stems under `Engine/Shaders/Private/Lumen/` | D3D12 compute screen-probe GI | Gathers diffuse light bounce from scene geometry, filters directional probe radiance and traces sky visibility. |
| `Editor/MainFrame/Private/HomeScreen/SHomeScreen.cpp` | Matching Rust stem under `Editor/MainFrame` | Dedicated MainFrame crate | Home tab with native recent project history and opaque Slate presentation. |
| `Developer/TextureCompressor/Private/TextureCompressorModule.cpp` | Matching Rust stem under `Developer/TextureCompressor` | Dedicated TextureCompressor crate | Generates linear texture mipmap chains consumed by analytic gradient filtering in material sampling. |
| `Runtime/D3D12RHI/Private/D3D12Query.cpp` | Matching Rust stem | FD3D12Query | Fenced D3D12 GPU timestamp query heap measuring per-pass viewport execution times. |
| `Runtime/Engine/Private/UnrealClient.cpp` | Matching Rust stem | Viewport stat counters | Displays live `stat unit` frame and GPU pass timings in active viewports. |
| `Runtime/Renderer/Private/SceneViewState.cpp` | Matching Rust stem | FSceneViewState | Retains per-view instance masks, sky scattering and SkyLight SH caches across frames. |
| `Runtime/Slate/Private/Widgets/Views/SHeaderRow.cpp` | Matching Rust stem | SHeaderRow | Arranges and resizes Scene Outliner fill columns through Slate header splitters. |
| `Runtime/ApplicationCore/Private/Windows/WindowsPlatformApplicationMisc.cpp` | Matching Rust stem | FWindowsPlatformApplicationMisc | Connects Slate cut, copy and paste to the native Windows Unicode clipboard. |
| `Runtime/Slate/Private/Widgets/Text/SlateEditableTextLayout.cpp` | Matching Rust stem | FSlateEditableTextLayout | DPI caret hit testing, drag/Shift selection, UTF-8 replacement and local text undo/redo. |
| `Runtime/Slate/Private/Widgets/Views/STreeView.cpp` | Matching Rust stem | STreeView | Sticky Outliner ancestor stacking and alternating tree row rendering. |
| `Runtime/SlateCore/Private/Widgets/SWindow.cpp` | Matching Rust stem | SWindow | Starship window border geometry and chrome framing. |
| `Runtime/Engine/Private/Components/ArrowComponent.cpp` | Matching Rust stem | UArrowComponent | Projects directional editor arrows for PlayerStart, DirectionalLight and SkyAtmosphere actors. |
| `Runtime/Slate/Private/Widgets/SToolTip.cpp` | Matching Rust stem | SToolTip | Localized delayed Slate tooltip layout and compositing. |
| `Runtime/SlateRHIRenderer/Private/SlateRHIRenderingPolicy.cpp` | Matching Rust stem | FSlateRHIRenderingPolicy | Linear-light mipmap filtering and alpha hit-proxy sampling for masked editor billboards. |
| `Runtime/Engine/Private/Components/CapsuleComponent.cpp` | Matching Rust stem | UCapsuleComponent | Reads PlayerStart capsule dimensions and projects depth-tested selection wireframes. |
| `Runtime/Core/Private/Serialization/CompactBinary.cpp` | Matching Rust stem | CompactBinary | Validates native UE 6 Compact Binary containers and exposes borrowed object fields. |
| `Developer/Zen/Private/ZenServerInterface.cpp` | Matching Rust stem under `Developer/Zen` | Dedicated Zen crate | Probes local Zen server and data directory off the editor thread for status bar reporting. |
| `Editor/PropertyEditor/Private/SDetailNameArea.cpp` | Matching Rust stem | SDetailNameArea | Renders Details selection header and pins actor inspection independently of viewport selection. |
| `Runtime/Slate/Private/Widgets/Input/SSpinBox.cpp` | Matching Rust stem | SSpinBox | Distinguishes click-to-type vs drag scrubbing for typed and mixed multi-actor transform values. |
| `Runtime/Core/Private/Math/BasicMathExpressionEvaluator.cpp` | Matching Rust stem | FBasicMathExpressionEvaluator | Evaluates arithmetic and compound assignments inside Slate numeric spin boxes. |
| `Runtime/Engine/Private/ActorEditorUtils.cpp` | Matching Rust stem | ActorEditorUtils | Validates and normalizes edited actor display labels. |
| `Runtime/Slate/Private/Widgets/Text/SInlineEditableTextBlock.cpp` | Matching Rust stem | SInlineEditableTextBlock | Provides inline F2 actor label editing in Scene Outliner and Details. |
| `Runtime/Engine/Private/Materials/Material.cpp` | `Runtime/RenderAssets/Private/Materials/MaterialDefaultPaths.rs` | Material default paths | Resolves unassigned mesh surfaces from native engine and project material defaults. |
| `Runtime/Slate/Private/Widgets/Input/SComboButton.cpp` | Matching Rust stem | SComboButton | Arranges Outliner and toolbar dropdown buttons from measured content and arrow metrics. |
| `Editor/UnrealEd/Private/EditorActorFolders.cpp` | Matching Rust stem | EditorActorFolders | Transactional Scene Outliner actor folder creation, grouping, validation and inline renaming. |
| `Runtime/Slate/Private/Widgets/Notifications/SPopUpErrorText.cpp` | Matching Rust stem | SPopUpErrorText | Localized Slate inline validation error popups rendered with nine-slice brushes. |
| `Runtime/CoreUObject/Private/Misc/PackageName.cpp` | Matching Rust stem | FPackageName | Resolves mounted long package names and legacy material identities across engine and project roots. |
| `Runtime/Slate/Private/Widgets/Views/SExpanderArrow.cpp` | Matching Rust stem | SExpanderArrow | Arranges Scene Outliner tree expander arrows and recursive branch expand/collapse toggles. |
| `Runtime/D3D12RHI/Private/{D3D12Adapter,D3D12Texture}.cpp` | Matching Rust stems | FD3D12AdapterDesc and FD3D12Texture | Selects high-performance DXGI hardware adapters and manages offscreen D3D12 render targets. |
| `Developer/ShaderCompilerCommon/Private/ShaderMinifier.cpp` | Matching Rust stem | ShaderMinifier | Preprocesses and strips mounted upstream UE 6 HLSL shaders for DXC compilation. |
| `Runtime/SlateCore/Public/Rendering/SlateCachedElementData.h` | Matching Rust stem | FSlateCachedElementData | Retains Slate window draw elements across frames and repaints only invalidated regions. |
| `Runtime/CoreUObject/Private/UObject/{Class,Field,ScriptCore}.cpp` | Matching Rust stems | UFunction, FField and Kismet VM | Loads Blueprint function/field exports and executes decoded Kismet bytecode frames in Rust. |
| `Runtime/CoreUObject/Public/UObject/Script.h` | Matching Rust stem | EExprToken bytecode decoder | Decodes UE 6 Kismet expressions and validates x64 script jump offsets and call targets. |
| `Runtime/Engine/Private/Pawn.cpp` | Matching Rust stem | APawn | Receives native movement/look/jump input dispatched from executed Blueprint events. |
| `Runtime/CoreUObject/Private/UObject/ScriptClass.cpp` | Matching Rust stem | ScriptClass | Links Blueprint event graph delegates and persistent VM execution frames across inherited classes. |
| `Plugins/EnhancedInput/Source/EnhancedInput/{Private,Public}/*.cpp` | `Engine/Plugins/EnhancedInput/Source/EnhancedInput/{Private,Public}/*.rs` | Dedicated EnhancedInput plugin crate | Parses native mapping contexts, triggers, modifiers, subsystems and Blueprint delegate bindings. |
| `Runtime/Engine/Private/{Character,GameModeBase,Components/CharacterMovementComponent}.cpp` | Matching Rust stems under `Engine/Private/` | Gameplay framework | Resolves project GameMode defaults, spawns Characters at PlayerStart and integrates character movement. |
| `Runtime/Launch/Private/LaunchPlayer.cpp` | Matching Rust stem | LaunchPlayer | Connects live Win32 keyboard/mouse events through EnhancedInput and Blueprint VM to the `UnrealGame` D3D12 viewport. |
| `Runtime/Experimental/Chaos/{Public/Chaos/GJK.h,Private/Chaos/TriangleMeshImplicitObject.cpp}` | Matching Rust stems under `Runtime/Experimental/Chaos/` | Dedicated Chaos physics crate | Implements GJK capsule sweeps against triangle-mesh BVH hierarchies used by `CharacterMovementComponent`. |
| `Editor/UnrealEd/Private/PlayLevel.cpp` | Matching Rust stem | PlayLevel (PIE/SIE) | Runs Play In Editor, Pause, single-frame Step, Stop, `F8` Eject/Possess and `Alt+S` Simulate in active viewports. |
| `Runtime/Engine/Private/Slate/SceneViewport.cpp` | Matching Rust stem | FSceneViewport | Shares viewport mouse capture, `Shift+F1` focus release and enhanced mouse input between PIE and `UnrealGame`. |
| `Runtime/ApplicationCore/Private/Windows/WindowsMessageInputDevice.cpp` | Matching Rust stem | FWindowsMessageInputDevice | Registers and decodes Win32 Raw Input (`WM_INPUT`) high-precision relative mouse packets. |
| `Runtime/D3D12RHI/Private/D3D12UAV.cpp` | Matching Rust stem | FD3D12UnorderedAccessView | Dispatches mounted upstream UE 6 structured UAV clear compute shaders on D3D12. |
| `Runtime/Engine/Private/Components/LocalLightComponent.cpp` | Matching Rust stem | ULocalLightComponent | Loads World Partition point and spot light properties, mobility and photometric attenuation parameters. |
| `Runtime/Engine/Private/Lights/LightUnitConversion.cpp` | Matching Rust stem | FLightUnitConversion | Converts point and spot light intensities across Candelas, Lumens and Unitless photometric scales. |
| `Runtime/Engine/Private/PrimitiveDrawingUtils.cpp` | Matching Rust stem | PrimitiveDrawingUtils | Draws wireframe attenuation spheres and spot cones for selected local lights in editor viewports. |
| `Runtime/Engine/Classes/GameFramework/WorldSettings.h` | Matching Rust stem | AWorldSettings | Reads persistent level map GameMode overrides and world gravity settings from `.umap` exports. |
| `Runtime/InputCore/Private/{InputCoreTypes,Windows/WindowsPlatformInput}.cpp` | Matching Rust stems under `Runtime/InputCore/` | Dedicated InputCore crate | Maps side-specific Windows virtual keys, modifiers and mouse wheel pulses for `EnhancedInput`. |
| `Runtime/Engine/Private/PostProcessVolume.cpp` | Matching Rust stem | APostProcessVolume | Loads World Partition post-process volumes and blends exposure/film settings per camera position. |
| `Runtime/Slate/Public/Widgets/Input/SNumericEntryBox.h` | Matching Rust stem | SNumericEntryBox | Renders Starship colored-axis numeric entry fields with integrated `SSpinBox` editing in Details panels. |
| `Developer/ToolWidgets/Private/SWidgetDrawer.cpp` | Matching Rust stem under `Developer/ToolWidgets` | SWidgetDrawer | Hosts resizable slide-out Content Browser and Output Log drawers anchored to the editor status bar. |
| `Editor/ContentBrowser/Private/AssetViewWidgets.cpp` | Matching Rust stem | AssetViewWidgets | Renders native Content Browser folder and asset thumbnail tiles with type color bars and legends. |
| `Editor/PropertyEditor/Private/UserInterface/PropertyEditor/SPropertyEditorAsset.cpp` | Matching Rust stem | SPropertyEditorAsset | Displays mesh and material asset pickers with native embedded thumbnails inside Details rows. |
| `Runtime/Engine/Classes/Components/SceneComponent.h` | Matching Rust stem | USceneComponent | Stores root component identity and `EComponentMobility` edited transactionally through Details. |
| `Editor/ContentBrowser/Private/{ContentBrowserConfig,Menus/ContentBrowserMenus}.cpp` | Matching Rust stems | ContentBrowserConfig and ContentBrowserMenus | Persists Content Browser source/filter state and renders `+ Add`, `Import`, `Save All`, breadcrumb and filter menus. |
| `Editor/LevelEditor/Private/LevelEditorContentBrowser.cpp` | Matching Rust stem | LevelEditorContentBrowser | Connects Content Browser asset import, save-all and drawer actions to the Level Editor. |
| `Editor/LevelEditor/Private/{SActorDetails,LevelEditorMenu}.cpp` | Matching Rust stems | SActorDetails and LevelEditorMenu | Hosts Details actor component trees/sections and searchable File/View Mode menu command layouts. |
| `Editor/PropertyEditor/Private/SDetailsViewBase.cpp` | Matching Rust stem | SDetailsViewBase | Manages Details section filter pills, transform channel dropdowns, reset-to-default arrows and property scrolling. |
| `Developer/OutputLog/Private/{OutputLogStyle,SOutputLogView}.cpp` | Matching Rust stems under `Developer/OutputLog` | OutputLogStyle and SOutputLogView | Renders dockable/drawer Output Log with searchable filtered scrollback, category filters and command history. |
| `Runtime/Slate/Private/Framework/MultiBox/SMenuBuilder.cpp` | Matching Rust stem | SMenuBuilder | Builds searchable Starship dropdown menus with section headers, radio/check glyphs, submenu arrows and right-aligned shortcuts. |
| `Editor/MainFrame/Private/HomeScreen/{HomeScreenSettings,HomeScreenWeb}.cpp` | Matching Rust stems | HomeScreenSettings and HomeScreenWeb | Persists Home Screen startup behavior and renders sidebar navigation, project creation and resource links. |
| `Editor/GameProjectGeneration/Private/GameProjectUtils.cpp` | Matching Rust stem | GameProjectUtils | Generates new `.uproject` directories from templates directly from the Home Screen UI. |
| `Runtime/RHI/Private/RHIResources.cpp` | Matching Rust stem | RHIResources | Defines RHI texture mip-chain descriptors and subresource transfer regions. |
| `Runtime/D3D12RHI/Private/{D3D12TextureCopy,D3D12TextureTransfer}.cpp` | Matching Rust stems | D3D12TextureCopy and D3D12TextureTransfer | Uploads material Texture2D mip chains to default heaps and copies texture regions via mounted UE 6 `CopyTextureCS`. |
| `Runtime/D3D12RHI/Private/{D3D12HitProxy,D3D12SimpleElements,D3D12TexturePreview,D3D12Wireframe}.cpp` | Matching Rust stems | D3D12 hardware raster passes | Implements depth-tested HitProxy rasterization, simple-element texture previews and indexed wireframe viewports. |
| `Runtime/D3D12RHI/Private/{D3D12BasePass,D3D12RenderTarget,D3D12Resolve}.cpp` | Matching Rust stems | D3D12 GBuffer BasePass & resolve | Rasterizes opaque GBuffer targets with shared reversed-Z depth and resolves viewport buffers. |
| `Runtime/Renderer/Private/{HitProxyRendering,BasePassRendering}.cpp` | Matching Rust stems | HitProxyRendering and BasePassRendering | Builds scene draw lists for hardware HitProxy picking, wireframe and opaque GBuffer BasePass rendering. |
| `Editor/UnrealEd/Private/DragTool_FrustumSelect.cpp` | Matching Rust stem | DragTool_FrustumSelect | Marquee-selects viewport actors using GPU-rasterized depth-tested HitProxy IDs. |
| `Runtime/SlateRHIRenderer/Private/SlateRHIResourceManager.cpp` | Matching Rust stem | SlateRHIResourceManager | Manages GPU texture resources bound into retained Slate rendering and Texture Editor previews. |
| `Runtime/CoreUObject/Private/UObject/{ScriptArray,PropertyStruct}.cpp` | Matching Rust stems | ScriptArray and PropertyStruct | Executes Kismet array operations, by-ref pins and reflected spatial struct (`FVector`/`FRotator`/`FTransform`) composition. |
| `Runtime/Engine/Private/{KismetArrayLibrary,KismetMathLibrary,KismetSystemLibrary}.cpp` | Matching Rust stems | Kismet Blueprint libraries | Implements Blueprint standard array, spatial math/transform and latent system library nodes. |
| `Runtime/Engine/{Private/LatentActionManager.cpp,Public/DelayAction.h}` | Matching Rust stems | FLatentActionManager and FDelayAction | Schedules and resumes Blueprint latent delay nodes across game ticks. |
| `Runtime/Engine/Private/{SkeletalMesh,SkeletalMeshModel,SkeletalMeshLODModel,SkinnedMeshCPUSkinning}.cpp` | Matching Rust stems | SkeletalMesh & CPU skinning | Decodes native UE 6 skeletal mesh bind poses, LODs and skins weighted vertices from animated poses. |
| `Runtime/Engine/Private/Animation/{AnimDataModel,AnimSequence,BonePose}.cpp` | Matching Rust stems | Animation runtime | Decodes native `AnimSequence` FK tracks, bone poses and reference skeleton remapping. |
| `Runtime/MovieScene/Private/Channels/MovieSceneFloatChannel.cpp` | Matching Rust stem under `Runtime/MovieScene` | Dedicated MovieScene crate | Evaluates native UE 6 MovieScene keyframe float channels driving animation tracks. |
| `Editor/{Persona/Private/AnimationEditorViewportClient,SkeletonEditor/Private/{SkeletonEditor,SSkeletonTree}}.cpp` | Matching Rust stems under `Editor/Persona` & `Editor/SkeletonEditor` | Dedicated Persona & SkeletonEditor crates | Provides interactive skeleton tree inspection, pose viewport and FK animation playback. |
| `Runtime/D3D12RHI/Private/D3D12MeshPreview.cpp` | Matching Rust stem | D3D12MeshPreview | Renders depth-tested skinned skeletal mesh previews and bone weight overlays through D3D12. |
| `Editor/SkeletonEditor/Private/{SkeletalMeshPreview,SBlendSpaceGridWidget}.cpp` | Matching Rust stems | Persona skinned & BlendSpace widgets | Drives interactive Persona mesh previews, timeline scrubbing and 1D/2D BlendSpace sampling grids. |
| `Runtime/Engine/Private/Animation/{BlendSpace,BlendSpace1D,BlendSpaceData,AnimSync,AimOffsetBlendSpace}.cpp` | Matching Rust stems | BlendSpace, AimOffset & AnimSync | Evaluates triangulated 2D/1D BlendSpaces, marker sync groups and mesh-space Aim Offsets. |
| `Editor/EditorWidgets/Private/STransportControl.cpp` | Matching Rust stem under `Editor/EditorWidgets` | Dedicated EditorWidgets crate | Renders animation playback transport controls with icons, tooltips and sync marker seeking. |
| `Editor/{Persona/Private/SAnimNotifyPanel,SkeletonEditor/Private/{AnimBlueprintPreview,SkeletonEditorCommands}}.cpp` | Matching Rust stems | Persona notify & AnimBP preview | Displays sync marker/notify tracks and previews baked Animation Blueprint state machines. |
| `Runtime/Engine/Private/Animation/{AnimBlueprintGeneratedClass,AnimInstance,AnimInstanceProxy,AnimNode_StateMachine,ExposedValueHandler}.cpp` | Matching Rust stems | Animation Blueprint runtime | Loads baked AnimBP state machines and evaluates compiled `FExposedValueHandler` property access driven by Blueprint events. |
| `Runtime/Engine/Private/{Animation/AnimNode_CopyPoseFromMesh,Camera/CameraComponent,Components/SkeletalMeshComponent}.cpp` | Matching Rust stems | Possessed skeletal character & camera | Evaluates `CopyPoseFromMesh`, animates Blueprint character meshes and resolves bone-attached first-person cameras. |
| `Runtime/Renderer/Private/SkeletalMeshRendering.cpp` | Matching Rust stem | SkeletalMeshRendering | Submits animated first-person skinned meshes with camera projection and D3D12 depth/scene occlusion. |
| `Runtime/ImageCore/Private/ImageCoreDelta.cpp` | Matching Rust stem under `Runtime/ImageCore` | Dedicated ImageCore crate | Decodes UE delta-encoded texture sources for skinned character material base colors. |
| `Runtime/Engine/Private/Materials/{MaterialExpressions,MaterialUniformExpressions}.cpp` | Matching Rust stems | Material expression & uniform evaluation | Evaluates inherited material textures, uniform expressions, first-person projection and camera masks. |
| `Runtime/Renderer/Private/{FirstPersonRendering,SceneVisibility}.cpp` | Matching Rust stems | FirstPersonRendering and SceneVisibility | Evaluates first-person camera-mask clipping, frustum culling and posed section compaction prior to lighting. |
| `Runtime/Launch/Private/LaunchEngineLoop.cpp` | Matching Rust stem | LaunchEngineLoop | Drives the standalone runtime engine loop for possessed gameplay ticks and frame rendering. |

Paths without an explicit root are relative to `Engine/Source/`. The source path inventory was checked at `8c550612d0b4`. Each entry describes the current subset.
