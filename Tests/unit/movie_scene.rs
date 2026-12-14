use movie_scene::FMovieSceneFloatChannel;

/// Check fractional sampling and cyclic offsets against two serialized editor keys.
pub fn run() -> Result<(), String> {
    let mut bytes = vec![1, 1];
    for value in [4_i32, 2, 0, 10, 28, 2] {
        bytes.extend(value.to_le_bytes());
    }
    for v in [3.0_f32, 8.] {
        bytes.extend(v.to_le_bytes());
        bytes.extend([0; 24]);
    }
    for value in [0_i32, 0, 30, 1, 0] {
        bytes.extend(value.to_le_bytes())
    }
    let curve =
        FMovieSceneFloatChannel::read(&bytes).map_err(|e| format!("Decode linear keys: {e}"))?;
    for (time, value) in [(-5., 0.5), (0., 3.), (5., 5.5), (10., 8.), (15., 10.5)] {
        assert_eq!(curve.evaluate(time), Ok(Some(value)));
    }
    Ok(())
}
