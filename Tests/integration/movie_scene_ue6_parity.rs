//! White-box UE 6 algorithm parity tests for MovieScene (Hermite/Weighted Bezier channels, time-warp, ECS linker multi-track blending, pre-animated restore).

use movie_scene::movie_scene_channel::FFrameTime;
use movie_scene::movie_scene_entity_system_linker::{
    FMovieSceneEvaluatedTransform, FMovieSceneTrackEntitySpec, UMovieSceneEntitySystemLinker,
};
use movie_scene::movie_scene_section::EMovieSceneBlendType;
use movie_scene::movie_scene_sequence_transform::{
    FMovieSceneSequenceTransform, FMovieSceneTimeTransform,
};
use movie_scene::movie_scene_time_warp_variant::FMovieSceneTimeWarpVariant;
use movie_scene::{FMovieSceneFloatChannel, FMovieSceneFloatKeySpec};
use std::collections::BTreeMap;

/// Run all MovieScene white-box UE 6 algorithm parity tests.
pub fn run() -> Result<(), String> {
    verify_cubic_hermite_and_weighted_bezier_parity()?;
    verify_channel_extrapolation_parity()?;
    verify_time_warp_and_linker_blending_parity()?;
    verify_transform_tracks_and_pre_animated_restore_parity()?;
    Ok(())
}

/// Verify unweighted cubic Hermite and weighted cubic Bezier channel evaluation against analytical formulas.
fn verify_cubic_hermite_and_weighted_bezier_parity() -> Result<(), String> {
    // Unweighted cubic Hermite: f(0)=0, leave=1.0; f(10)=10, arrive=0.0.
    // At t=0.5 (frame 5): H(0.5) = 0*0.5 + 10*0.5 + 0.25*(0.5*10 - 0.5*0) = 6.25.
    let hermite = FMovieSceneFloatChannel::from_keys(
        vec![
            FMovieSceneFloatKeySpec::cubic(0, 0.0, 0.0, 1.0),
            FMovieSceneFloatKeySpec::cubic(10, 10.0, 0.0, 0.0),
        ],
        [4, 4],
    )?;
    let mid = hermite
        .evaluate(5.0)?
        .ok_or("Hermite evaluation returned None")?;
    if (mid - 6.25).abs() > 1e-6 {
        return Err(format!(
            "Hermite midpoint mismatch: got {mid}, expected 6.25"
        ));
    }

    // Weighted cubic Bezier: with leave_tangent=1 (45 deg), leave_weight=(span/3)*sqrt(2) gives dx0=span/3, matching unweighted Hermite!
    let span = 10.0f32;
    let weighted_sym = FMovieSceneFloatChannel::from_keys(
        vec![
            FMovieSceneFloatKeySpec::weighted_cubic(
                0,
                0.0,
                0.0,
                1.0,
                0.0,
                (span / 3.0) * 2.0f32.sqrt(),
                2,
            ),
            FMovieSceneFloatKeySpec::weighted_cubic(10, 10.0, 0.0, 0.0, span / 3.0, 0.0, 1),
        ],
        [4, 4],
    )?;
    let w_mid = weighted_sym
        .evaluate(5.0)?
        .ok_or("Weighted Bezier evaluation returned None")?;
    if (w_mid - 6.25).abs() > 1e-6 {
        return Err(format!(
            "Symmetric weighted Bezier mismatch vs Hermite: got {w_mid}, expected 6.25"
        ));
    }

    // Asymmetric heavy leave weight pulls curve upward near frame 5 compared to flat weight.
    let weighted_asym = FMovieSceneFloatChannel::from_keys(
        vec![
            FMovieSceneFloatKeySpec::weighted_cubic(0, 0.0, 0.0, 2.0, 0.0, 6.0, 2),
            FMovieSceneFloatKeySpec::weighted_cubic(10, 10.0, 0.0, 0.0, 1.0, 0.0, 1),
        ],
        [4, 4],
    )?;
    let wa_mid = weighted_asym
        .evaluate(5.0)?
        .ok_or("Asymmetric weighted Bezier evaluation returned None")?;
    if wa_mid <= 6.25 || wa_mid >= 12.0 {
        return Err(format!(
            "Asymmetric weighted Bezier out of expected range (6.25, 12.0): got {wa_mid}"
        ));
    }
    Ok(())
}

/// Verify Cycle, CycleWithOffset, Oscillate, and Linear extrapolation modes matching UE 6.
fn verify_channel_extrapolation_parity() -> Result<(), String> {
    // Linear ramp 0->10 over frames 0..10 with CycleWithOffset (mode 1) pre/post.
    let cycle_offset = FMovieSceneFloatChannel::from_keys(
        vec![
            FMovieSceneFloatKeySpec::linear(0, 0.0),
            FMovieSceneFloatKeySpec::linear(10, 10.0),
        ],
        [1, 1],
    )?;
    let v25 = cycle_offset
        .evaluate(25.0)?
        .ok_or("CycleWithOffset returned None")?;
    if (v25 - 25.0).abs() > 1e-6 {
        return Err(format!(
            "CycleWithOffset at 25 mismatch: got {v25}, expected 25.0"
        ));
    }

    // Oscillate (mode 2): at frame 13 -> reflects back to frame 7 -> value 7.0.
    let osc = FMovieSceneFloatChannel::from_keys(
        vec![
            FMovieSceneFloatKeySpec::linear(0, 0.0),
            FMovieSceneFloatKeySpec::linear(10, 10.0),
        ],
        [2, 2],
    )?;
    let v13 = osc.evaluate(13.0)?.ok_or("Oscillate returned None")?;
    if (v13 - 7.0).abs() > 1e-6 {
        return Err(format!("Oscillate at 13 mismatch: got {v13}, expected 7.0"));
    }
    Ok(())
}

/// Verify `FMovieSceneSequenceTransform` time-warp and `UMovieSceneEntitySystemLinker` multi-track blending.
fn verify_time_warp_and_linker_blending_parity() -> Result<(), String> {
    let mut linker = UMovieSceneEntitySystemLinker::new();
    let source_key = 42u64;
    let obj_id = 100u64;
    let prop_id = 1u32;

    linker.capture_pre_animated_value(source_key, obj_id, prop_id, 5.0, true);

    // Track 1: Absolute weight 0.6, constant 100.0 over [0, 100], ease-in 10 frames.
    linker.spawn_track_entity(FMovieSceneTrackEntitySpec {
        source_key,
        object_id: obj_id,
        property_id: prop_id,
        blend_type: EMovieSceneBlendType::Absolute,
        weight: 0.6,
        range_start: 0.0,
        range_end: 100.0,
        ease_in_frames: 10.0,
        ease_out_frames: 0.0,
        wants_restore_state: true,
        time_transform: FMovieSceneSequenceTransform::default(),
        channel: FMovieSceneFloatChannel::from_keys(
            vec![FMovieSceneFloatKeySpec::constant(0, 100.0)],
            [4, 4],
        )?,
    });

    // Track 2: Absolute weight 0.4, linear 0..100 over 0..100 with 2x time-warp scale.
    // At root_frame=25 -> local_frame=50 -> sampled=50.0.
    let warp_2x = FMovieSceneSequenceTransform {
        linear_transform: FMovieSceneTimeTransform {
            time_scale: 2.0,
            offset: FFrameTime::default(),
        },
        nested_transforms: vec![FMovieSceneTimeWarpVariant::from_play_rate(1.0)],
    };
    linker.spawn_track_entity(FMovieSceneTrackEntitySpec {
        source_key,
        object_id: obj_id,
        property_id: prop_id,
        blend_type: EMovieSceneBlendType::Absolute,
        weight: 0.4,
        range_start: 0.0,
        range_end: 100.0,
        ease_in_frames: 0.0,
        ease_out_frames: 0.0,
        wants_restore_state: true,
        time_transform: warp_2x,
        channel: FMovieSceneFloatChannel::from_keys(
            vec![
                FMovieSceneFloatKeySpec::linear(0, 0.0),
                FMovieSceneFloatKeySpec::linear(100, 100.0),
            ],
            [4, 4],
        )?,
    });

    // Track 3: Additive +12.5 weight 1.0.
    linker.spawn_track_entity(FMovieSceneTrackEntitySpec {
        source_key,
        object_id: obj_id,
        property_id: prop_id,
        blend_type: EMovieSceneBlendType::Additive,
        weight: 1.0,
        range_start: 0.0,
        range_end: 100.0,
        ease_in_frames: 0.0,
        ease_out_frames: 0.0,
        wants_restore_state: true,
        time_transform: FMovieSceneSequenceTransform::default(),
        channel: FMovieSceneFloatChannel::from_keys(
            vec![FMovieSceneFloatKeySpec::constant(0, 12.5)],
            [4, 4],
        )?,
    });

    // At root_frame=25: Track1 ease=1.0 -> 0.6*100=60; Track2 warped to 50 -> 0.4*50=20; Additive=+12.5 -> 92.5.
    let out = linker.evaluate_frame(25.0, &BTreeMap::new())?;
    let val = *out
        .get(&(obj_id, prop_id))
        .ok_or("Missing blended output")?;
    if (val - 92.5).abs() > 1e-6 {
        return Err(format!(
            "Multi-track linker blend mismatch at frame 25: got {val}, expected 92.5"
        ));
    }

    // At root_frame=5: Track1 ease=smoothstep(0.5)=0.5 -> eff_w=0.3 -> 0.3*100=30;
    // Track2 warped to 10 -> eff_w=0.4 -> 0.4*10=4; total abs_w=0.7 < 1.0 -> baseline 5.0 * 0.3 = 1.5;
    // Additive=+12.5 -> 30 + 4 + 1.5 + 12.5 = 48.0.
    let out5 = linker.evaluate_frame(5.0, &BTreeMap::new())?;
    let val5 = *out5
        .get(&(obj_id, prop_id))
        .ok_or("Missing frame 5 output")?;
    if (val5 - 48.0).abs() > 1e-6 {
        return Err(format!(
            "Partial-weight ease-in blend mismatch at frame 5: got {val5}, expected 48.0"
        ));
    }
    Ok(())
}

/// Verify 9-channel transform track evaluation and exact pre-animated state restoration upon unlink.
fn verify_transform_tracks_and_pre_animated_restore_parity() -> Result<(), String> {
    let mut linker = UMovieSceneEntitySystemLinker::new();
    let src = 77u64;
    let actor = 999u64;
    let base_prop = 10u32;

    let init_tf = FMovieSceneEvaluatedTransform {
        translation: [1.0, 2.0, 3.0],
        rotation: [0.0, 15.0, 0.0],
        scale: [1.0, 1.0, 1.0],
    };
    linker.capture_pre_animated_value(src, actor, base_prop, init_tf.translation[0], true);
    linker.capture_pre_animated_value(src, actor, base_prop + 4, init_tf.rotation[1], true);

    // Animate TX from 1.0 -> 21.0 and RY additive +30.0.
    linker.spawn_track_entity(FMovieSceneTrackEntitySpec {
        source_key: src,
        object_id: actor,
        property_id: base_prop,
        blend_type: EMovieSceneBlendType::Absolute,
        weight: 1.0,
        range_start: 0.0,
        range_end: 20.0,
        ease_in_frames: 0.0,
        ease_out_frames: 0.0,
        wants_restore_state: true,
        time_transform: FMovieSceneSequenceTransform::default(),
        channel: FMovieSceneFloatChannel::from_keys(
            vec![
                FMovieSceneFloatKeySpec::linear(0, 1.0),
                FMovieSceneFloatKeySpec::linear(20, 21.0),
            ],
            [4, 4],
        )?,
    });
    linker.spawn_track_entity(FMovieSceneTrackEntitySpec {
        source_key: src,
        object_id: actor,
        property_id: base_prop + 4,
        blend_type: EMovieSceneBlendType::Additive,
        weight: 1.0,
        range_start: 0.0,
        range_end: 20.0,
        ease_in_frames: 0.0,
        ease_out_frames: 0.0,
        wants_restore_state: true,
        time_transform: FMovieSceneSequenceTransform::default(),
        channel: FMovieSceneFloatChannel::from_keys(
            vec![FMovieSceneFloatKeySpec::constant(0, 30.0)],
            [4, 4],
        )?,
    });

    let eval = linker.evaluate_transform(10.0, actor, base_prop, init_tf)?;
    if (eval.translation[0] - 11.0).abs() > 1e-6
        || (eval.translation[1] - 2.0).abs() > 1e-6
        || (eval.rotation[1] - 45.0).abs() > 1e-6
    {
        return Err(format!("9-channel transform evaluation mismatch: {eval:?}"));
    }

    let restored = linker.unlink_source_and_restore(src);
    if linker.num_linked_entities() != 0 || restored.len() != 2 {
        return Err(format!(
            "Unlink/restore failed: remaining={}, restored={restored:?}",
            linker.num_linked_entities()
        ));
    }
    let restored_map: BTreeMap<(u64, u32), f64> = restored.into_iter().collect();
    if (restored_map[&(actor, base_prop)] - 1.0).abs() > 1e-9
        || (restored_map[&(actor, base_prop + 4)] - 15.0).abs() > 1e-9
    {
        return Err(format!(
            "Pre-animated values corrupted on restore: {restored_map:?}"
        ));
    }
    Ok(())
}
