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
| `Programs/UnrealBuildTool/Modes/BuildMode.cs`, `TestMode.cs`, `UnrealHeaderToolMode.cs` | Same stems under `Modes/` | Rust implementations | Rust-only source checks and PNG comparison live in `System/Audit.rs` and `Modes/VisualDiff.rs`. |
| `Runtime/Core/Public/Math/IntRect.h`, `IntPoint.h` | Same stems in `Public/Math/` | Rust module declarations | The rectangle module re-exports the point type. |
| `Runtime/CoreUObject/Public/UObject/ObjectMacros.h` | `Runtime/CoreUObject/Public/UObject/ObjectMacros.rs` | Rust declarative macros | Compile-time property descriptors. |
| `Runtime/Engine/Classes/Engine/World.h`, `Classes/GameFramework/Actor.h` | Same stems under `Classes/` | Type definitions | The world crate re-exports its actor. |
| `Runtime/{ApplicationCore,RHI,SlateCore,Slate,SlateRHIRenderer}` | Same relative module and source paths with `.rs` extensions | Rust module roots | WindowsWindow, RHI, DrawElements, SCanvas and SlateRHIRenderer. |
| `Editor/{LevelEditor,SceneOutliner,PropertyEditor,ContentBrowser,UnrealEd}` | Corresponding `Private/*.rs` files | Cargo crate roots | SLevelEditor, LevelEditorToolBar, SLevelViewport, SSceneOutliner, SDetailsView, SContentBrowser and UnrealEdEngine. |

Paths without an explicit root are relative to `Engine/Source/`. The source path inventory was checked at `8c550612d0b4`. Each entry describes the current subset.
