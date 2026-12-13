# UE 6 to UE-Rust Structure Mapping

This document tracks any path adaptation strictly required by Rust/Cargo module, syntax, or compilation constraints while preserving 1:1 traceability to Unreal Engine 6 (`ue6-main`).

## Rules

- Default rule: mirror `Engine/Source/<Category>/<Module>/...` directly 1:1 with UE 6 (`ue6-main`), preserving file and directory organization without artificial splits.
- Only when Rust/Cargo compilation or module rules strictly require an adaptation, keep the original UE path clearly recognizable and log the mapping below.

## Mapping Table

| UE 6 Path | UE-Rust Path | Reason | Notes |
| --- | --- | --- | --- |
| *(populated as modules are implemented)* | | | |
