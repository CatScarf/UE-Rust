# UE-Rust

A pure, safe Rust rewrite of **Unreal Engine 5.9 (latest preview baseline)** targeting 1:1 structural and naming parity, complete subsystem functionality, and a pixel-aligned Slate editor interface.

## Goals

- **1:1 Structure & Naming**: Mirror Unreal Engine 5.9 module layout, directory hierarchy, and core conceptual naming, with minimal documented splits only where required to keep crates, modules, and files fast and maintainable.
- **Pure Safe Rust**: Enforce `#![forbid(unsafe_code)]` across all project-authored crates with zero linking or FFI against Unreal Engine C++ code.
- **Pixel-Aligned Editor**: Rebuild `SlateCore` and `Slate` from the ground up in Rust to match the UE 5.9 Editor layout, styling, docking, and rendering pixel-for-pixel (verified at `1920x1080`, `100%` DPI).
- **Independent, Fast Test Suite**: Keep all unit, integration, and visual tests outside `Engine/` under `Tests/`, with sub-10ms unit tests and sub-5s non-visual suite execution.
- **Windows x64 First**: Prioritize Windows x64 Editor and Runtime while preserving clean cross-platform directory boundaries.

## Repository Layout

```text
UE-Rust/
├── AGENTS.md           # Engineering, safety, testing, and Git workflow rules
├── README.md           # Project overview and quickstart
├── docs/
│   ├── ROADMAP.md      # Vertical-slice milestones and dependency order
│   ├── MAPPING.md      # UE 5.9 -> Rust structural split & naming mapping
│   ├── PARITY.md       # Module-by-module implementation & verification ledger
│   └── DEVIATIONS.md   # Documented upstream UE 5.9 bug deviations
├── Engine/             # Pure safe Rust engine & editor crates (1:1 with UE 5.9)
└── Tests/              # Independent unit, integration, and visual test suites
```

## Verification Gates

Every commit must satisfy all quality checks:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

Visual pixel-alignment regression tests live under `Tests/visual/` and are executed separately so the core test loop remains instant.

## Tracking Documents

- [Roadmap](docs/ROADMAP.md)
- [Structure Mapping](docs/MAPPING.md)
- [Parity Ledger](docs/PARITY.md)
- [Upstream Bug Deviations](docs/DEVIATIONS.md)
