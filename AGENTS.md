# UE-Rust Engineering Guidelines

This repository hosts **UE-Rust**, a pure safe Rust rewrite of **Unreal Engine 5.9 (latest preview baseline)**. All contributors and autonomous agents working in this repository must follow these rules without exception.

## 1. Mission & Parity Requirements

- **Reference Baseline**: Unreal Engine 5.9 latest preview (`5.9.0-preview-2` / `5.9` branch).
- **1:1 Structure & Naming Parity**: Replicate the UE 5.9 directory hierarchy, module boundaries, and core conceptual naming 1:1.
  - Structural adjustments are allowed only when required to satisfy the Rust/module size limits in Section 4.
  - Any split or renamed path must remain unmistakably traceable to its original UE path and must be recorded in `docs/MAPPING.md`.
- **Feature Parity**: Implement real, complete behavior matching UE 5.9 semantics rather than superficial approximations.
- **Pixel-Aligned Editor UI**: Reimplement the editor UI using a pure Rust `SlateCore` / `Slate` architecture (layout, styling, docking, tabs, splitters, typography) and verify pixel alignment against UE 5.9 Editor reference screenshots at fixed `1920x1080` (`100%` DPI).
- **Upstream Bug Deviations**: If an intentional behavioral difference is introduced because UE 5.9 itself contains a bug, document the upstream file path, line range, reproduction steps, and rationale in `docs/DEVIATIONS.md`.
- **Target Platform Priority**: Focus first on **Windows x64 (Editor + Runtime)** with modern GPU backends (DX12 / Vulkan via safe Rust wrappers). Keep cross-platform directory boundaries intact without spending effort on stubbing mobile or console backends prematurely.
- **English Only**: `AGENTS.md`, `README.md`, all documentation under `docs/`, commit messages, and code comments must be written in English.

## 2. Safety, Dependency, and Anti-Stub Rules

- **Zero `unsafe` in Project Code**: Enforce `unsafe_code = "forbid"` at the Cargo workspace level across all project-authored crates.
- **Zero UE C++ Linking**: Never link against, bind to, or shell out to original Unreal Engine C++ source, static libraries, or DLLs.
- **Permitted External Dependencies**:
  - Mature, safe Rust crates for OS, windowing, threading, and GPU abstraction (e.g., `winit`, `wgpu`, `parking_lot`, `rayon`, `tracing`, `bytemuck`).
  - Pure Rust equivalents or safe bindings solely for libraries that are already third-party in upstream UE (`Engine/Source/ThirdParty`, such as zlib, FreeType, HarfBuzz, libpng, libjpeg, DXC/SPIR-V tooling).
  - Epic-authored modules (`Core`, `CoreUObject`, `RHI`, `SlateCore`, `Slate`, `RenderCore`, `Renderer`, `Engine`, `Chaos`, `UnrealEd`, etc.) must be rewritten in pure safe Rust.
- **No Stubs or Fake Implementations**:
  - Do not commit empty placeholder files, skeletal structs with unimplemented methods, `todo!()`, `unimplemented!()`, hardcoded outputs, or mock-only logic.
  - Work depth-first by vertical slices: build complete, verifiable layers (`ubt` -> `Core` -> `CoreUObject` -> `ApplicationCore`/`RHI` -> `SlateCore`/`Slate` -> `RenderCore`/`Renderer` -> `Engine` -> `UnrealEd`) and reach a live runnable editor early.
- **Clean-Room Copyright Discipline**: Never copy upstream UE C++ source code, copyright headers, proprietary comments, or unlicensed proprietary assets into this repository.

## 3. Rust Build Infrastructure & Unified `ubt` CLI Workflow

- **Rust Replacement for UE Build Tooling**: Replace Unreal Engine build, reflection-generation, and automation infrastructure — including **UBT (UnrealBuildTool)**, **UHT (UnrealHeaderTool)**, **UAT (UnrealAutomationTool)**, target/module dependency orchestration, and asset/shader build automation — with pure safe Rust tools. Do not invoke original C#/.NET UBT/UAT binaries or rely on ad-hoc shell/batch scripts for core workflows.
- **Single Authoritative Entry Point (`ubt`)**: Maintain the Rust `ubt` workspace crate under `Engine/Source/Programs/UnrealBuildTool` (Cargo package `ubt`, with `.cargo/config.toml` alias `ubt = "run --package ubt --"`). Every compilation/build, test run, acceptance verification, visual diff, and Editor/Runtime launch must be executed through `cargo ubt <subcommand>` (equivalently `cargo run -p ubt -- <subcommand>`), never through ad-hoc binary paths or manual command chains.
- **Required `ubt` Subcommands**:
  - `cargo ubt build [--release] [--target <editor|runtime|all>]`: Rust-native target and module build orchestration (UBT replacement).
  - `cargo ubt test [--unit | --integration | --visual]`: Runs independent test suites under `Tests/` and enforces fast-test latency targets.
  - `cargo ubt verify`: Full pre-commit and acceptance gate — executes `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, repository compliance audits (zero `unsafe`, zero `.unwrap()`, crate <= 100 files, module <= 15 entries, file <= 500 lines, zero tests inside `Engine/`), and the fast non-visual `Tests/` suite with latency budget verification.
  - `cargo ubt launch <editor|runtime> [--release] [-- <args>...]`: Single reproducible entry point to build and launch the UE-Rust Editor or Runtime.
  - `cargo ubt codegen`: Rust-native reflection/metadata generation pipeline (UHT replacement) as reflection modules come online.
  - `cargo ubt visual-diff`: Captures `1920x1080` (`100%` DPI) Editor renders and computes pixel-level diffs against UE 5.9 Editor reference baselines.
- **Foundation First**: Build a clean, functional `ubt` workspace foundation before scaling out engine modules so every subsequent build, test, acceptance check, and launch runs through `cargo ubt`.

## 4. Coding Standards

### General Code Rules

- Keep comments concise and high-signal (Linus style); avoid redundant narration. All comments must be in English.
- Every function must have a single-line English doc/line comment summarizing its purpose; omit boilerplate `Args` / `Returns` sections.
- Keep functions to <= 50 lines whenever practical; strongly avoid exceeding 100 lines.
- Keep source files to <= 500 lines whenever practical; strongly avoid exceeding 1000 lines.
- Keep each module directory to <= 15 entries (files and subdirectories combined); create submodules when a module grows beyond 15 entries.
- Prefer methods and associated items on structs/enums/traits over large collections of free functions and bare module globals.

### Rust Rules

- Format all code with `rustfmt` and verify with `cargo fmt --all -- --check`.
- Pass strict linting with `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
- Never use `.unwrap()`. Propagate errors upward with contextual wrapping (e.g., `Failed to <operation>: <inner error>`) so failures preserve a clear causal chain. `.unwrap_or` / `.unwrap_or_else` may be used for expected default fallbacks.
- When a single `use` statement would import more than 5 items from a module, import the parent module instead and qualify calls with `::`.
- Keep every crate to <= 100 source files to maintain fast incremental builds.
- Use `tracing` with timestamps for all engine and editor logging; avoid raw `println!` outside CLI entrypoints or explicit diagnostic tools.
- Configure fast build defaults early (workspace crate layering, fast linker such as `lld-link` where available, and clean feature gates) to prevent incremental compile times from degrading.

## 5. Testing Standards

- **Independent Test Tree**: Place all unit tests, integration tests, and visual regression tests outside `Engine/` under the top-level `Tests/` directory. Do not place test suites inside `Engine/`.
- **Blazing-Fast Execution**:
  - Standard unit tests must complete in **< 10 ms per test**.
  - The entire non-visual unit and integration test suite must complete in **< 5 seconds**.
  - Avoid sleeps, network access, large disk scans, and live GPU initialization in standard unit tests.
- **Visual Regression Tests**: Isolate offscreen/windowed pixel-comparison tests for editor UI parity under `Tests/visual/` behind a dedicated test target or feature so standard `cargo test` remains instant.

## 6. Git & Commit Workflow

- **Pre-Commit Review**: Inspect `git status`, `git diff`, and untracked files before every commit. Never blindly batch-commit unreviewed changes.
- **Artifact Hygiene**: Never commit build outputs, caches, or temporary files (`target/`, `Binaries/`, `Intermediate/`, `Saved/`, `DerivedDataCache/`, logs, crash dumps, temporary archives, or scratch probes). Update `.gitignore` whenever new generated artifact patterns appear.
- **Large Files**: Files exceeding 1 MB are allowed when legitimately required by the project (such as reference textures, fonts, or visual baselines), while keeping generated and temporary artifacts excluded.
- **20-Minute Commit Cadence**:
  - Commit and push verified incremental progress roughly every 20 minutes during active development.
  - Initial reference-environment setup and initial toolchain/baseline compilation are excluded from this cadence.
  - **Quality Gate**: Never commit broken builds, formatting errors, Clippy warnings, or failing tests just to meet the 20-minute window. Break large tasks into small, compilable, test-passing increments.
  - Update `docs/PARITY.md` (and `docs/MAPPING.md` / `docs/DEVIATIONS.md` when applicable) alongside relevant commits.
