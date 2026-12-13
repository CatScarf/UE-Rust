# UE 6 to UE-Rust Structure Mapping

This document tracks every structural split or path adaptation made to satisfy Rust crate/module/file size limits while preserving 1:1 traceability to Unreal Engine 6 (`ue6-main`).

## Rules

- Default rule: mirror `Engine/Source/<Category>/<Module>/...` directly.
- When a crate exceeds 100 files, split it into cohesive sub-crates under the same module tree and log the mapping below.
- When a module exceeds 15 entries or a file exceeds 500 lines, subdivide into named submodules reflecting the original UE file and log the mapping below.

## Mapping Table

| UE 6 Path | UE-Rust Path | Reason | Notes |
| --- | --- | --- | --- |
| *(populated as modules are implemented)* | | | |
