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
| DEV-003 | `Engine/Source/Runtime/SignalProcessing/Private/CheckedAudioBuffer.cpp` lines 94-104 | `DoCheck` stores the return value of `CheckBuffer` in `bFailedChecks`; because `CheckBuffer` returns true on success, a passing check marks the buffer failed and suppresses later checks. | Sets the sticky failure state and failed flags only when `check_buffer` returns false, so passing checks allow later validation. | `Tests/unit/audio_algorithms.rs` (`checked_audio_buffer`) |
| DEV-004 | `Engine/Source/Runtime/SignalProcessing/Private/VoiceProcessing.cpp` lines 37-45 | `FMovingAverager::SetNumSamples` reallocates the delay buffer but leaves `BufferCursor` unchanged, so shrinking the buffer can index past its new end. | Resets the delay cursor when the buffer is reallocated. | `Tests/unit/audio_dsp.rs` (`voice_processing`) |
| DEV-005 | `Engine/Source/Runtime/SignalProcessing/Private/Granulator.cpp` line 780 | `FGranularSynth::Generate` clears only `NumFrames` floats while writing `2 * NumFrames` interleaved stereo samples, leaving half the output buffer uncleared. | Clears all interleaved stereo samples before accumulating grains. | `Tests/unit/audio_dsp.rs` (`granulator`) |
| DEV-006 | `Engine/Source/Runtime/SignalProcessing/Private/DelayStereo.cpp` lines 153-157 | `FDelayStereo::ProcessAudioFrame` declares `BiquadRight = BiquadFilters[1]` but invokes `BiquadLeft.ProcessAudioFrame` on `RightDelayIn`, mutating left filter state for both channels unlike `ProcessAudio`. | Filters the right delay feedback path through `biquad_filters[1]` matching `process_audio`. | `Tests/integration/audio_ue6_reference.rs` (`stereo_delay_reference`) |
| DEV-007 | `Engine/Source/Runtime/Engine/Classes/Sound/QuartzSubscription.cpp` lines 225-229 | `FQuartzOffset::GetOffsetInAudioFrames` multiplies `OffsetInMilliseconds` by `1000.0` instead of dividing by `1000.0` when computing `OffsetInSeconds`, scaling millisecond anticipation offsets by 1,000,000x. | Divides `OffsetInMilliseconds` by `1000.0` to compute seconds before multiplying by `SampleRate`, matching `FQuantizedNotify::OverrideFramesUntilExec`. | `Tests/integration/audio_ue6_reference.rs` (`quartz_subsystem_reference`) |
| DEV-008 | `Engine/Source/Runtime/AudioMixer/Private/SoundWaveDecoder.cpp` lines 420-426 | Stereo-to-mono downmix increments `InputSampleIndex` by 1 instead of 2 per frame, averaging overlapping samples `(s[i], s[i+1])` instead of stereo pairs `(L[i], R[i])` and halving playback speed. | Advances by 2 interleaved source samples per output frame (`0.5 * (pair[0] + pair[1])`). | `Tests/unit/audio_decoders_and_synth.rs` (`test_sound_wave_decoder_and_dev008`) |
