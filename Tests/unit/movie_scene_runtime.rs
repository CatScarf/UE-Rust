use movie_scene::movie_scene_blending_accumulator::FMovieSceneBlendingAccumulator;
use movie_scene::movie_scene_bool_channel::FMovieSceneBoolChannel;
use movie_scene::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime};
use movie_scene::movie_scene_compiled_data_manager::UMovieSceneCompiledDataManager;
use movie_scene::movie_scene_easing_curves::{
    EMovieSceneBuiltInEasing, UMovieSceneBuiltInEasingFunction,
};
use movie_scene::movie_scene_entity_ids::FComponentMask;
use movie_scene::movie_scene_entity_system_linker::UMovieSceneEntitySystemLinker;
use movie_scene::movie_scene_entity_system_runner::FMovieSceneEntitySystemRunner;
use movie_scene::movie_scene_entity_system_types::ESystemPhase;
use movie_scene::movie_scene_eval_time_system::UMovieSceneEvalTimeSystem;
use movie_scene::movie_scene_interpolation::{
    FCachedInterpolation, FCachedInterpolationKind, FCachedInterpolationRange,
};
use movie_scene::movie_scene_piecewise_curve::FPiecewiseCurve;
use movie_scene::movie_scene_section::{EMovieSceneBlendType, UMovieSceneSection};
use movie_scene::movie_scene_sequence::UMovieSceneSequence;
use movie_scene::movie_scene_sequence_player::{
    FMovieSceneSequencePlaybackSettings, UMovieSceneSequencePlayer,
};
use movie_scene::movie_scene_time_helpers::FMovieSceneFrameRange;
use movie_scene::movie_scene_time_warp_channel::{
    ETimeWarpChannelDomain, FMovieSceneTimeWarpChannel,
};
use movie_scene::movie_scene_track::UMovieSceneTrack;

/// Run all MovieScene runtime white-box verification checks.
pub fn run() -> Result<(), String> {
    test_piecewise_curve_and_time_warp()?;
    test_player_compilation_and_blending()?;
    test_entity_system_pipeline()?;
    Ok(())
}

/// Verify piecewise curve analytic integration, differentiation, and time-warp inverse dilation.
fn test_piecewise_curve_and_time_warp() -> Result<(), String> {
    let mut curve = FPiecewiseCurve::default();
    curve.values.push(FCachedInterpolation {
        range: FCachedInterpolationRange::finite(FFrameNumber(0), FFrameNumber(10)),
        kind: FCachedInterpolationKind::Linear {
            origin: 2.0,
            slope: 3.0,
        },
    });
    let integral = curve.integral();
    let deriv = curve.derivative();
    let mid = FFrameTime::from_frame(4);
    if (curve.evaluate(mid).unwrap_or(0.0) - 14.0).abs() >= 1e-6 {
        return Err("piecewise linear evaluation mismatch".into());
    }
    if (deriv.evaluate(mid).unwrap_or(0.0) - 3.0).abs() >= 1e-6 {
        return Err("piecewise derivative mismatch".into());
    }
    if (integral.evaluate(mid).unwrap_or(0.0) - 32.0).abs() >= 1e-6 {
        return Err("piecewise integral mismatch".into());
    }

    let mut warp = FMovieSceneTimeWarpChannel {
        domain: ETimeWarpChannelDomain::PlayRate,
        ..FMovieSceneTimeWarpChannel::default()
    };
    warp.data.add_key(FFrameNumber(0), 2.0);
    warp.data.add_key(FFrameNumber(10), 4.0);
    warp.dilate(FFrameNumber(0), 2.0);
    if warp.data.times[1] != FFrameNumber(20)
        || (warp.data.values[0] - 1.0).abs() >= 1e-6
        || (warp.data.values[1] - 2.0).abs() >= 1e-6
    {
        return Err("time-warp inverse dilation mismatch".into());
    }
    Ok(())
}

/// Verify MovieScene sequence compilation, player stepping, easing, and blending accumulator.
fn test_player_compilation_and_blending() -> Result<(), String> {
    let mut seq = UMovieSceneSequence::new("TestSeq");
    seq.movie_scene.tick_resolution = FFrameRate {
        numerator: 60,
        denominator: 1,
    };
    seq.movie_scene.playback_range = FMovieSceneFrameRange::new(0, 120);

    let mut track = UMovieSceneTrack::new("TransformTrack");
    track.add_section(UMovieSceneSection {
        section_range: FMovieSceneFrameRange::new(0, 60),
        overlap_priority: 1,
        ..UMovieSceneSection::default()
    });
    track.add_section(UMovieSceneSection {
        section_range: FMovieSceneFrameRange::new(30, 120),
        overlap_priority: 2,
        ..UMovieSceneSection::default()
    });
    seq.movie_scene.tracks.push(track);

    let mut compiler = UMovieSceneCompiledDataManager::default();
    let compiled_id = compiler.compile(&seq);
    if compiler
        .find_entry(compiled_id)
        .map(|c| c.track_segments[0].len())
        != Some(3)
    {
        return Err("compiled segment split count mismatch".into());
    }

    let mut player = UMovieSceneSequencePlayer::default();
    player.initialize(
        seq,
        FMovieSceneSequencePlaybackSettings {
            play_rate: 1.0,
            ..FMovieSceneSequencePlaybackSettings::default()
        },
    );
    player.play();
    let t1 = player.update(0.5);
    if (t1.as_decimal() - 30.0).abs() >= 1e-4 {
        return Err("sequence player tick position mismatch".into());
    }

    let mut bool_ch = FMovieSceneBoolChannel::default();
    bool_ch.data.add_key(FFrameNumber(0), false);
    bool_ch.data.add_key(FFrameNumber(10), true);
    if bool_ch.evaluate(FFrameTime::from_frame(5)) != Some(false)
        || bool_ch.evaluate(FFrameTime::from_frame(15)) != Some(true)
    {
        return Err("bool channel evaluation mismatch".into());
    }

    let quad = UMovieSceneBuiltInEasingFunction {
        easing_type: EMovieSceneBuiltInEasing::QuadIn,
    };
    if (quad.evaluate(0.5) - 0.25).abs() >= 1e-6 {
        return Err("quad-in easing evaluation mismatch".into());
    }

    let mut blend = FMovieSceneBlendingAccumulator::default();
    blend.blend_token(1, 0, EMovieSceneBlendType::Absolute, 100.0, 0.5);
    blend.blend_token(1, 0, EMovieSceneBlendType::Additive, 10.0, 1.0);
    if (blend.resolve(1, 0, 20.0) - 70.0).abs() >= 1e-6 {
        return Err("blending accumulator resolution mismatch".into());
    }
    Ok(())
}

/// Verify MovieScene EntitySystem linker, EvalTimeSystem, directed graph, and runner flush.
fn test_entity_system_pipeline() -> Result<(), String> {
    let mut linker = UMovieSceneEntitySystemLinker::new();
    let s1 = linker
        .system_graph
        .add_system("EvalTime", ESystemPhase::Evaluation);
    let s2 = linker
        .system_graph
        .add_system("Blend", ESystemPhase::Evaluation);
    linker.system_graph.add_prerequisite(s1, s2);
    if linker
        .system_graph
        .update_execution_order(ESystemPhase::Evaluation)
        != vec![s1, s2]
    {
        return Err("entity system graph topological order mismatch".into());
    }

    let mut mask = FComponentMask::default();
    mask.set(linker.built_in_components.eval_time);
    let entity = linker.entity_manager.allocate_entity(mask);
    let eval_sys = UMovieSceneEvalTimeSystem::default();
    if eval_sys.run(&mut linker, FFrameTime::from_frame(42)) != 1 {
        return Err("eval time system updated count mismatch".into());
    }
    if linker
        .entity_manager
        .get_scalar(entity, linker.built_in_components.eval_time)
        != Some(42.0)
    {
        return Err("eval time component value mismatch".into());
    }

    let mut runner = FMovieSceneEntitySystemRunner::default();
    runner.queue_update(1, true);
    if runner.flush(&linker) != 2 {
        return Err("entity system runner flush count mismatch".into());
    }
    Ok(())
}
