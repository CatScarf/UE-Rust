use std::time::{Duration, Instant};
use ubt::{Mode, Suite, Target, audit, test_mode};

/// Measure each case independently of process startup.
fn check(name: &str, run: impl FnOnce()) -> Result<(), String> {
    let start = Instant::now();
    run();
    let elapsed = start.elapsed();
    eprintln!("{name}: {elapsed:?}");
    test_mode::budget(name, elapsed, Duration::from_millis(10))
}

/// Exercise CLI validation, source policy and exact timing boundaries.
fn main() -> Result<(), String> {
    let parse = |args: &str| {
        Mode::parse(
            &args
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    };
    check("build", || {
        assert_eq!(
            parse("build --target runtime --release"),
            Ok(Mode::Build {
                target: Target::Runtime,
                release: true
            })
        );
        assert!(parse("build --target").is_err());
        assert!(parse("build --release --release").is_err());
    })
    .map_err(|e| format!("Build options: {e}"))?;
    check("dispatch", || {
        assert_eq!(parse("test"), Ok(Mode::Test(Suite::Fast)));
        assert!(parse("test --unit --visual").is_err());
        assert!(parse("launch all").is_err());
        assert_eq!(
            parse("launch editor -- --release"),
            Ok(Mode::Launch {
                target: Target::Editor,
                release: false,
                args: vec!["--release".into()]
            })
        );
    })
    .map_err(|e| format!("Command routing: {e}"))?;
    check("audit",||{
        assert!(audit::source("#[test]",true).is_err());
        assert!(audit::source("#[test]",false).is_ok());
        assert!(audit::source("unsafe { operation() }",false).is_err());
        assert!(audit::source("let value = unsafe { operation() };",false).is_err());
        assert!(audit::source("#[allow(unsafe_code)]\n// SAFETY: Live handle.\nlet value =\nunsafe { operation() };",false).is_ok());
    }).map_err(|e| format!("Source policy: {e}"))?;
    check("rectangles", || {
        use ue_core::{FIntPoint, FIntRect};
        let mut rect = FIntRect::new(-10, 0, 20, 30);
        assert!(rect.contains(FIntPoint { x: -10, y: 0 }));
        assert!(!rect.contains(FIntPoint { x: 20, y: 15 }));
        rect.clip(FIntRect::new(25, 5, 50, 80));
        assert_eq!((rect.width(), rect.height()), (0, 25));
    })
    .map_err(|e| format!("Rectangle checks: {e}"))?;
    check("time limits", || {
        for limit in [Duration::from_millis(10), Duration::from_secs(5)] {
            assert!(test_mode::budget("case", limit, limit).is_err());
            assert!(test_mode::budget("case", limit - Duration::from_nanos(1), limit).is_ok());
        }
    })
}
