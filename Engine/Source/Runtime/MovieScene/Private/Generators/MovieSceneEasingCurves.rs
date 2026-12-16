/// Built-in easing curve family matching UE 6 EMovieSceneBuiltInEasing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneBuiltInEasing {
    #[default]
    Linear = 0,
    SinIn = 1,
    SinOut = 2,
    SinInOut = 3,
    QuadIn = 4,
    QuadOut = 5,
    QuadInOut = 6,
    Cubic = 7,
    CubicIn = 8,
    CubicOut = 9,
    CubicInOut = 10,
    HermiteCubicInOut = 11,
    QuartIn = 12,
    QuartOut = 13,
    QuartInOut = 14,
    QuintIn = 15,
    QuintOut = 16,
    QuintInOut = 17,
    ExpoIn = 18,
    ExpoOut = 19,
    ExpoInOut = 20,
    CircIn = 21,
    CircOut = 22,
    CircInOut = 23,
}

/// Built-in analytic easing evaluator matching UE 6 UMovieSceneBuiltInEasingFunction.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UMovieSceneBuiltInEasingFunction {
    pub easing_type: EMovieSceneBuiltInEasing,
}

impl UMovieSceneBuiltInEasingFunction {
    /// Evaluate easing curve at normalized `t` in `[0, 1]` matching UE 6 Impl formulas.
    pub fn evaluate(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let sin_out = |x: f32| (0.5 * std::f32::consts::PI * x).sin();
        let sin_in = |x: f32| 1.0 - sin_out(1.0 - x);
        let exp_in = |x: f32| {
            if x <= 0.0 {
                0.0
            } else {
                2.0_f32.powf(10.0 * (x - 1.0))
            }
        };
        let exp_out = |x: f32| 1.0 - exp_in(1.0 - x);
        let circ_in = |x: f32| 1.0 - (1.0 - x * x).max(0.0).sqrt();
        let circ_out = |x: f32| 1.0 - circ_in(1.0 - x);
        let in_out = |x: f32, f_in: fn(f32) -> f32, f_out: fn(f32) -> f32| {
            if x < 0.5 {
                0.5 * f_in(2.0 * x)
            } else {
                0.5 + 0.5 * f_out(2.0 * x - 1.0)
            }
        };

        match self.easing_type {
            EMovieSceneBuiltInEasing::Linear => t,
            EMovieSceneBuiltInEasing::SinIn => sin_in(t),
            EMovieSceneBuiltInEasing::SinOut => sin_out(t),
            EMovieSceneBuiltInEasing::SinInOut => 0.5 * (1.0 - (std::f32::consts::PI * t).cos()),
            EMovieSceneBuiltInEasing::QuadIn => t * t,
            EMovieSceneBuiltInEasing::QuadOut => 1.0 - (1.0 - t) * (1.0 - t),
            EMovieSceneBuiltInEasing::QuadInOut => {
                in_out(t, |x| x * x, |x| 1.0 - (1.0 - x) * (1.0 - x))
            }
            EMovieSceneBuiltInEasing::Cubic | EMovieSceneBuiltInEasing::HermiteCubicInOut => {
                t * t * (3.0 - 2.0 * t)
            }
            EMovieSceneBuiltInEasing::CubicIn => t * t * t,
            EMovieSceneBuiltInEasing::CubicOut => 1.0 - (1.0 - t).powi(3),
            EMovieSceneBuiltInEasing::CubicInOut => {
                in_out(t, |x| x.powi(3), |x| 1.0 - (1.0 - x).powi(3))
            }
            EMovieSceneBuiltInEasing::QuartIn => t.powi(4),
            EMovieSceneBuiltInEasing::QuartOut => 1.0 - (1.0 - t).powi(4),
            EMovieSceneBuiltInEasing::QuartInOut => {
                in_out(t, |x| x.powi(4), |x| 1.0 - (1.0 - x).powi(4))
            }
            EMovieSceneBuiltInEasing::QuintIn => t.powi(5),
            EMovieSceneBuiltInEasing::QuintOut => 1.0 - (1.0 - t).powi(5),
            EMovieSceneBuiltInEasing::QuintInOut => {
                in_out(t, |x| x.powi(5), |x| 1.0 - (1.0 - x).powi(5))
            }
            EMovieSceneBuiltInEasing::ExpoIn => exp_in(t),
            EMovieSceneBuiltInEasing::ExpoOut => exp_out(t),
            EMovieSceneBuiltInEasing::ExpoInOut => {
                if t < 0.5 {
                    0.5 * exp_in(2.0 * t)
                } else {
                    0.5 + 0.5 * exp_out(2.0 * t - 1.0)
                }
            }
            EMovieSceneBuiltInEasing::CircIn => circ_in(t),
            EMovieSceneBuiltInEasing::CircOut => circ_out(t),
            EMovieSceneBuiltInEasing::CircInOut => {
                if t < 0.5 {
                    0.5 * circ_in(2.0 * t)
                } else {
                    0.5 + 0.5 * circ_out(2.0 * t - 1.0)
                }
            }
        }
    }
}
