# UE-Rust Engineering Guidelines

This repository hosts UE-Rust, a Rust rewrite of Unreal Engine 6 (latest `ue6-main` development branch). All contributors and autonomous agents working in this repository must follow these rules without exception.

## 1. Mission, Autonomy & Parity Requirements

- Cold-Start Continuity: On starting or resuming work, read `README.md`, `docs/PARITY.md`, `docs/MAPPING.md`, `docs/ROADMAP.md`, and `git log -n 10` first so every round builds cleanly on existing architecture and conventions.
- Speed-First Autonomous Execution:
  - Prioritize fast, tangible progress over over-engineering or exhaustive upfront verification; ship compilable, runnable vertical slices quickly and iteratively deepen functionality and visual fidelity.
  - Bulk Subsystem Translation First, Then Single Verify and Adjust: When a feature or rendering pass is missing or misaligned against Unreal Engine 6, read all related upstream UE 6 files together and bulk-translate the complete cohesive subsystem cluster (structs, parameter bindings, scheduling, and shader logic — roughly 1,500 to 3,500+ lines across related files) in one continuous coding pass before compiling, capturing, and tuning. Avoid reactive micro-patching loops (editing 50–150 lines, rebuilding, capturing a frame, and repeating every few minutes).
  - Batch Reads and Batch Writes: Read related reference and workspace files together in bulk rather than issuing one-file-at-a-time round-trips, and author cohesive multi-file modules or vertical slices in a single batch before checking compilation.
  - Fast Single-Crate Check While Iterating, Single Verify Before Commit: Use targeted `cargo check --release -p <crate>` (and single targeted unit tests) while editing and fixing compiler errors; run the full `cargo ubt verify` gate once right before committing rather than repeatedly mid-edit or running it twice back-to-back.
  - Coarse-Grained Visual & DumpGPU Verification: Complete a full cohesive rendering or UI block (at least 1,000–2,500+ lines of related subsystem translation) before running `DumpGPU` / `dump-diff` or capturing screenshots — target at most 1–2 GPU captures per hour rather than capturing every 5–10 minutes. Reuse existing `DumpDiff` / `DumpParameters` / `DumpProbe` / `DumpHistogram` / `DumpRadianceCache` commands rather than spending time authoring new one-off diagnostic subcommands.
  - Operate continuously round after round without pausing to wait for external prompts. Immediately plan and start the next round after each verified commit and push.
  - Treat any external messages as mid-run guidance or course corrections, never as stopping milestones; stop only on unrecoverable external credential or hardware failures.
- Reference Baseline: Unreal Engine 6 latest development branch (`ue6-main`).
- 1:1 Structure, Algorithm & Naming Parity: Replicate the UE 6 directory hierarchy, module boundaries, exact `Public/` vs `Private/` file paths and filename stems, core conceptual type names (`F*`/`U*`/`A*`/`E*`/`T*`), underlying algorithm logic, state machines, mathematical formulas, constants, and iteration order 1:1.
  - Every source file under `Engine/` must correspond to a real existing UE 6 file path and stem (zero invented filenames and no placing `Private/` files under `Public/` or moving a standalone UE module into an unrelated plugin). Pair each UE 6 `.h`/`.cpp` into one matching `.rs` file (and `<Module>.Build.cs` into `Cargo.toml` using `[lib] path = ...` without introducing `src/lib.rs`). Use standard Rust `snake_case` for methods and local variables to stay warning-free under strict Clippy.
  - Read the corresponding upstream `ue6-main` `.h`/`.cpp` implementation before authoring any Rust translation, and preserve its actual underlying algorithm logic in clean-room Rust (never substitute simplified textbook or foreign-engine algorithms, such as replacing UE 6 Chaos's leaf-bucket dirty-rebuild `TAABBTree` logic with a generic AVL binary tree). Internal memory layout and storage representations should use safe, idiomatic, high-performance Rust designs rather than mimicking awkward C++ pointer layouts.
  - Structural adjustments are allowed only when required by Rust/Cargo module or compilation constraints, or when splitting an oversized file into `<UE6Stem>_<SubPart>.rs` or sub-crates to maintain fast compile times.
  - Any adapted or split path must remain unmistakably traceable to its original UE path and must be recorded in `docs/MAPPING.md`.
- Milestone 1 (`Content Examples`): Use the official Unreal Engine 6 `Content Examples` project as the first major acceptance milestone. UE-Rust must directly open the unmodified `Content Examples` project, cover all showcase maps and engine features comprehensively (hardware rasterization BasePass/GBuffer, material graphs and shading models, Lumen, Nanite, shadows/VSM, post-processing, Niagara VFX, Chaos physics, skeletal animation/ControlRig, audio, decals, landscapes, Blueprints, and interactive gameplay), and achieve pixel-for-pixel visual alignment with official UE 6 from every camera viewpoint.
  - Milestone 1.1 (Native `DumpGPU` Per-Pass Frame Capture): Implement UE 6-aligned `DumpGPU` frame capture across `RenderCore`, `Renderer`, `D3D12RHI`, and Editor/CLI commands so UE-Rust can dump a complete single-frame GPU pass tree — including intermediate render targets and buffers (GBuffers, SceneDepth, HZB, ShadowDepth, Lumen screen probes/reflections/bent-normal, SceneColor, EyeAdaptation, PostProcess/Tonemap, and Slate UI), pass metadata, and per-pass GPU timings — in a structured layout directly comparable pass-by-pass against official UE 6 `DumpGPU` captures.
  - Milestone 1.2 (First Viewpoint Pass-by-Pass & Pixel-for-Pixel Alignment): Lock onto the primary camera viewpoint of `Content Examples` (`ExampleProjectWelcome`), use side-by-side `DumpGPU` captures from official UE 6 and UE-Rust to diff and align rendering pass-by-pass (BasePass/GBuffer, shadows, deferred lighting, Lumen GI/reflections, exposure, post-processing/ACES, 3D text, anti-aliasing) together with the surrounding Editor UI until pixel-for-pixel parity is achieved before expanding across the remaining maps and viewpoints.
- Full Feature Parity & Ultimate Acceptance Goal: Beyond the `Content Examples` milestone, replicate the complete feature set of Unreal Engine 6 — including Lumen, Nanite, MegaLights, Verse, Blueprint VM, materials, animation, Chaos physics, Niagara, audio, World Partition, and Editor workflows — to directly open and run unmodified non-C++ Unreal Engine 6 sample projects cleanly with full visual and gameplay parity.
- Pixel-for-Pixel Editor UI Parity (High Priority): Reproduce the UE 6 Editor UI 1:1 on a pure Rust `SlateCore` / `Slate` architecture (layout, color palette, proportions, icons, typography, glyph rasterization, docking, tabs, splitters, menus, toolbars, and all sub-panels) to achieve pixel-for-pixel consistency with official UE 6 at reference `1920x1080` (`100%` DPI). Every visual match must come directly from 1:1 parity with UE 6's styling, layout, and rendering implementation without hand-coded pixel compensations.
- Upstream Bug Deviations: If an intentional behavioral difference is introduced because UE 6 itself contains a bug, document the upstream file path, line range, reproduction steps, and rationale in `docs/DEVIATIONS.md`.
- Target Platform Priority: Focus first on Windows x64 (Editor + Runtime) with native D3D12RHI / VulkanRHI backends directly targeting OS/GPU APIs. Keep cross-platform directory boundaries intact without spending effort on stubbing mobile or console backends prematurely.
- English Only: `AGENTS.md`, `README.md`, all documentation under `docs/`, commit messages, and code comments must be written in English.

## 2. Safety, Dependency, and In-House Architecture Rules

- Minimal `unsafe` Policy: Enforce `unsafe_code = "deny"` at the Cargo workspace level. Avoid `unsafe` by default and permit it only when strictly necessary (such as unavoidable Win32/D3D12/Vulkan/FFI boundaries or low-level primitives with no safe equivalent), isolated to minimal blocks with localized `#[allow(unsafe_code)]` and a concise `// SAFETY:` comment justifying every invariant.
- Zero UE C++ Linking: Never link against, bind to, or shell out to original Unreal Engine C++ source, static libraries, or DLLs.
- No Framework Shortcuts — Build All UE Subsystems In-House:
  - Every subsystem authored in-house by Unreal Engine must be written in-house in Rust. Do not pull in mature high-level frameworks or core engine crates to shortcut implementation (e.g., no `wgpu`, `naga`/WGSL, `winit`, `egui`, `iced`, `gpui`, `bevy`, `glam`, `nalgebra`, or third-party UI/math/ECS/rendering engines).
  - Native RHI & Platform: Implement UE 6's `ApplicationCore` (`FWindowsApplication`/`FWindowsWindow`) directly over Win32, and implement `RHI` (`FDynamicRHI`) with native `D3D12RHI` (Direct3D 12 COM) and `VulkanRHI` directly over thin OS/GPU API bindings.
  - Direct Reuse of Upstream UE 6 Shaders: Reuse upstream Unreal Engine 6 HLSL shader code (`.usf`/`.ush`) directly rather than rewriting UE shaders by hand. Mount an external upstream UE 6 `Engine/Shaders` directory (e.g., via `UE_ENGINE_DIR` / `UE_SHADER_ROOT` or `ubt` settings) so our Rust `ShaderCompilerCommon`, `ShaderFormatD3D` (DXC), `RenderCore`/`ShaderCore`, `FGlobalShader`/`FShaderMap`/`FVertexFactory`, parameter bindings, and `D3D12RHI` preprocess, compile, and execute unmodified UE 6 shaders directly — both saving effort and continuously proving shader/RHI compatibility. Keep only minimal clean-room fallback/smoke shaders in this repository when no external UE 6 shader tree is configured, and never commit Epic-copyrighted upstream shader files into this `MIT OR Apache-2.0` repository.
  - Direct UE 6 Asset Compatibility: Directly support native UE 6 asset, package, project, and config formats (`.uasset`, `.umap`, `.uexp`, `.ubulk`, `.uproject`, `.uplugin`, `AssetRegistry`, `.ini`, `FPackageFileSummary`/`FNameMap`/`FObjectImport`/`FObjectExport`/`FArchive`, and IoStore/Zen `.utoc`/`.ucas` where applicable) for both loading and saving. Do not invent custom substitute asset formats instead of native UE 6 compatibility.
  - Proc-Macro Reflection (No UHT): Implement `CoreUObject` reflection natively with Rust procedural macros (Bevy-style derive/attribute macros) and eliminate `UHT` (`UnrealHeaderTool`) and external header-codegen steps completely. Place reflection proc-macros in a dedicated `proc-macro` crate (e.g., `CoreUObjectMacros`), and allow only crates that define reflected types to depend on it so lower-level crates' incremental compile times stay unaffected.
- Zero CDN & Cargo-Native Out-of-the-Box Distribution:
  - Do not build or depend on a UE-style external binary CDN (`Setup.bat` / `GitDependencies`) and do not bloat the Git repository with vendored prebuilt C/C++ third-party binaries.
  - Keep the repository lean so any developer with a standard Rust/Cargo toolchain can clone and directly build and run UE-Rust with strong compile and runtime performance.
- Permitted External Dependencies (Prefer crates.io):
  - Thin low-level OS and graphics API bindings from crates.io (such as `windows` for Win32/DXGI/Direct3D 12 and raw Vulkan FFI bindings such as `ash`).
  - For libraries that are already third-party in upstream UE 6 (`Engine/Source/ThirdParty`, such as compression, image codecs, hashing, font shaping/rasterization, DXC/SPIR-V tooling), prefer lightweight, high-performance crates.io Rust alternatives over vendored binary SDKs or external CDN downloads, plus `tracing` for timestamped logging.
  - All Epic-authored modules (`Core`, `CoreUObject`, `ApplicationCore`, `RHI`, `D3D12RHI`, `VulkanRHI`, `RenderCore`, `ShaderCore`, `SlateCore`, `Slate`, `SlateRHIRenderer`, `Renderer`, `Engine`, `Chaos`, `UnrealEd`, etc.) must be rewritten in-house in Rust.
- No Stubs or Fake Implementations:
  - Do not commit empty placeholder files, skeletal structs with unimplemented methods, `todo!()`, `unimplemented!()`, hardcoded outputs, or mock-only logic.
  - Work depth-first by vertical slices: build complete, verifiable layers (`ubt` -> `Core` -> `CoreUObject` -> `ApplicationCore`/`RHI` -> `SlateCore`/`Slate` -> `RenderCore`/`Renderer` -> `Engine` -> `UnrealEd`) and reach a live runnable editor early.
- Clean-Room Copyright Discipline: Never copy upstream UE C++ source code, upstream `.usf`/`.ush` shader files, copyright headers, proprietary comments, or unlicensed proprietary assets into this repository (load external UE 6 shaders and assets directly from disk at build/runtime instead). All project code is dual-licensed under `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`), and workspace crates declare `license = "MIT OR Apache-2.0"` via `[workspace.package]`.

## 3. Rust Build Tooling (`ubt`)

- Rust Replacement: Replace UE build and automation tools (UBT, UAT) with Rust under `Engine/Source/Programs/UnrealBuildTool` (Cargo package `ubt`, `.cargo/config.toml` alias `ubt = "run --release --package ubt --"`). Do not build or maintain `UHT` / `UnrealHeaderTool` (reflection is handled via isolated Rust proc-macros).
- Unified Entry Point: All compilation, testing, acceptance verification, visual diff, and Editor/Runtime launch workflows must run through `cargo ubt` (`build`, `test`, `verify`, `launch`, `visual-diff`) rather than ad-hoc scripts or direct binary invocation.
- Release by Default: Build, launch, test and verify use one optimized Cargo target cache. Only build and launch accept an explicit `--debug` opt-in. The dependency-free bootstrap chooses the Win64 linker before compiling the tool modes and engine. Respect an explicit target linker, prefer LLVM LLD when installed, then Rust-bundled LLD, then the platform default.
- Continuous Maintenance: Keep `ubt` fast, minimal, and up to date as new engine crates, shaders, and visual tests are added.

## 4. Coding Standards

### General Code Rules

- Keep comments concise and high-signal (Linus style); avoid redundant narration. All comments must be in English.
- Every function must have a single-line English doc/line comment summarizing its purpose; omit boilerplate `Args` / `Returns` sections.
- Prefer methods and associated items on structs/enums/traits over large collections of free functions and bare module globals.

### Rust Rules

- Format all code with `rustfmt` and verify with `cargo fmt --all -- --check`.
- Pass strict linting with `cargo clippy --release --workspace --all-targets --all-features -- -D warnings`.
- Never use `.unwrap()`. Propagate errors upward with contextual wrapping (e.g., `Failed to <operation>: <inner error>`) so failures preserve a clear causal chain. `.unwrap_or` / `.unwrap_or_else` may be used for expected default fallbacks.
- When a single `use` statement would import more than 5 items from a module, import the parent module instead and qualify calls with `::`.
- Use `tracing` with timestamps for all engine and editor logging; avoid raw `println!` outside CLI entrypoints or explicit diagnostic tools.
- Use incremental Release builds with optimization level 2, 256 codegen units, no debug info and no LTO. Compile external dependencies at level 3 without incremental compilation. Track clean and single-file rebuild timings, report each verify stage and reuse compiled shaders only for matching inputs and bytecode.
- Fast Compile Times: Actively maintain fast full and incremental compilation speed. Use a fast linker (such as `lld-link`), lean crate dependency graphs, clean feature gates, and split large UE modules into smaller focused sub-crates whenever compile times degrade, keeping each split clearly traceable to its original UE module path in `docs/MAPPING.md`.

## 5. Testing Standards

- Independent Test Tree: Place all unit tests, integration tests, performance tests, and visual regression tests outside `Engine/` under the top-level `Tests/` directory (`Tests/unit/`, `Tests/integration/`, `Tests/performance/`, `Tests/visual/`). Do not place test suites inside `Engine/`.
- Blazing-Fast Execution:
  - Standard unit tests must complete in < 10 ms per test.
  - The entire non-visual unit and integration test suite must complete in < 5 seconds.
  - Avoid sleeps, network access, large disk scans, and live GPU initialization in standard unit tests.
- Core Smoke Coverage First: During rapid bring-up, prioritize lean, fast smoke and integration tests covering core vertical execution paths over exhaustive fine-grained edge-case unit or visual regression suites for every minor helper.
- Performance Tests & Runtime Budget:
  - Place all performance tests under `Tests/performance/`, kept lean and very fast (completing within seconds, never long soak loops) behind a fast, repeatable test target so routine development stays swift.
  - Avoid premature micro-optimization while building out engine subsystems, but do not allow runtime performance to lag severely behind Unreal Engine 6: for equivalent implemented functionality, execution and frame cost must stay within 2x of Unreal Engine 6.
- White-Box Dual-Side Parity Gate (Rendering `DumpGPU` & Non-Rendering `SimOracle`):
  - Self-authored unit tests verify internal consistency only and are not sufficient to prove UE 6 parity.
  - Rendering subsystems must pass pass-by-pass `DumpGPU` intermediate-buffer and final-frame diff verification against official UE 6 captures.
  - Non-rendering subsystems (Chaos physics, Niagara VFX, SignalProcessing/AudioMixer, Animation/ControlRig, etc.) must pass white-box intermediate-state and end-to-end parity tests under `Tests/integration/` against official UE 6 golden snapshots (`SimOracle`) and real unmodified `Content Examples` assets (e.g., Chaos contact manifolds, normals, penetration depths, and single-step PBD `DeltaX`; Niagara SoA register slices, slot compaction order, and deterministic `FRandomStream` outputs; SignalProcessing biquad coefficients and sample-by-sample float32 impulse/PCM responses).
  - Wire translated subsystem modules into live `Engine` execution paths promptly rather than leaving isolated unit-tested API islands disconnected from runtime/editor worlds.
- Visual Regression Tests: Isolate offscreen/windowed pixel-comparison tests for Editor UI parity and multi-viewpoint `Content Examples` scene parity under `Tests/visual/` behind a dedicated test target or feature so standard `cargo test` remains instant.

## 6. Git & Commit Workflow

- Pre-Commit Review: Inspect `git status`, `git diff`, and untracked files before every commit. Never blindly batch-commit unreviewed changes.
- Artifact Hygiene: Never commit build outputs, caches, or temporary files (`target/`, `Binaries/`, `Intermediate/`, `Saved/`, `DerivedDataCache/`, logs, crash dumps, temporary archives, or scratch probes). Update `.gitignore` whenever new generated artifact patterns appear.
- Lean Git & Large Files: Keep the Git repository lean without vendoring large prebuilt third-party binaries or requiring an external CDN. Legitimate project files exceeding 1 MB are allowed only when genuinely required (such as compact reference fixtures or baselines), while keeping generated and temporary artifacts excluded.
- 25–40 Minute Bulk Cohesive Commit Cadence (1.5–2 Commits per Hour):
  - Stack related subsystem files into a single cohesive, substantial milestone increment (roughly 25–40 minutes of active bulk translation and 1,500–3,500+ lines of real code across a complete subsystem slice, rendering pass cluster, or multi-feature vertical pass) before running the full verification and commit/push gate.
  - Do not stop to run full `cargo ubt verify`, `DumpGPU`, commit, and push after every small sub-feature or 5–15 minute / 200–600 line change. Stay in the fast bulk-translation + `cargo check --release -p <crate>` loop until the entire cohesive block is implemented, then run one single verify/commit/push pass and immediately begin the next block. Avoid running a self-timer or polling loop.
  - Quality Gate: Never commit broken builds, formatting errors, Clippy warnings, or failing tests. Keep each cohesive increment compilable and test-passing while eliminating frequent verify/push churn.
  - Keep documentation concise and milestone-driven rather than writing verbose per-commit narrative logs: update `docs/PARITY.md`, `docs/MAPPING.md`, `docs/DEVIATIONS.md`, and the English 4-column progress table in `README.md` when meaningful subsystem progress or structural adaptations land (keeping `README.md` concise: intro, link to `AGENTS.md`, dual-license line, `## Run`, and that single table with repeating category names left blank after the first row of each group).
