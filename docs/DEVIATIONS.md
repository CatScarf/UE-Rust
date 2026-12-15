# Intentional Deviations from UE 6

Record every case where UE-Rust intentionally diverges from Unreal Engine 6 (`ue6-main`) behavior because the upstream implementation contains a verified bug.

## Required Fields

- **ID**: Sequential identifier (e.g., `DEV-001`).
- **UE 6 Reference**: Exact upstream file path, commit/tag, and line range.
- **Upstream Bug**: Concise description and reproduction trigger.
- **UE-Rust Behavior**: Exact corrected behavior implemented in UE-Rust.
- **Test Coverage**: Independent test case path under `Tests/`.

## Deviation Log

| ID | UE 6 Reference | Upstream Bug | UE-Rust Behavior | Test Coverage |
| --- | --- | --- | --- | --- |
| DEV-001 | `Engine/Source/Runtime/SignalProcessing/Public/DSP/GrainEnvelope.h` lines 107-115 | `GetValue` computes `NextIndex = Min(NumFrames, PrevIndex + 1)`, which equals `NumFrames` when `InFraction` is 1.0 and reads one element past the envelope. | Clamps the next index to the final valid envelope sample, so a fraction of 1.0 returns the last value without an out-of-range read. | `Tests/unit/audio_algorithms.rs` (`grain_envelope`) |
| DEV-002 | `Engine/Source/Runtime/SignalProcessing/Private/InterpolatedMultiTapDelay.cpp` lines 98-103 | When wrapping a read longer than the delay line, the zero-fill begins at `NumSamplesToEnd + SecondBufferNumSamples`, which is the end of the temporary buffer, and writes `FramesRemaining` samples past it. | Copies the available wrapped samples, then zero-fills only the remaining frames within the temporary buffer. | `Tests/unit/audio_effects.rs` (`interpolated_multi_tap_delay`) |
