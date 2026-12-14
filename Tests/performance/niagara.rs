use ::niagara::UNiagaraSystem;
use std::path::Path;
use ue_core::transform::{FQuat, FTransform};

/// Exercise deterministic particle reconstruction from native lightweight Niagara systems.
pub fn run(engine: &Path) -> Result<(), String> {
    let root = engine.join("Plugins/FX/Niagara/Content/DefaultAssets/Templates/Systems");
    if !root.try_exists().map_err(|e| format!("Templates: {e}"))? {
        return Ok(());
    }
    let origin = FTransform {
        translation: [0.; 3],
        rotation: FQuat::from_rotator([0.; 3]),
        scale: [1.; 3],
    };
    for (name, expected) in [
        ("FountainLightweight", 45),
        ("DirectionalBurstLightweight", 75),
        ("MinimalLightweight", 1),
    ] {
        let file = root.join(format!("{name}.uasset"));
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let system = UNiagaraSystem::read(&bytes).map_err(|e| format!("{name}: {e}"))?;
        let [emitter] = system.stateless.as_slice() else {
            return Err(format!("{name} expected one emitter"));
        };
        let mut particles = Vec::new();
        let mut reference = Vec::new();
        emitter
            .simulate(127, origin, 0.5, 1. / 30., &mut reference)
            .map_err(|e| format!("{name} reference: {e}"))?;
        let start = std::time::Instant::now();
        let mut total = 0;
        let mut peak = 0;
        for frame in 1..=180 {
            particles.clear();
            emitter
                .simulate(127, origin, frame as f32 / 60., 1. / 60., &mut particles)
                .map_err(|e| format!("{name} frame {frame}: {e}"))?;
            total += particles.len();
            peak = peak.max(particles.len());
            if frame == 30
                && (particles.len() != expected
                    || particles.len() != reference.len()
                    || particles.iter().zip(&reference).any(|(a, b)| {
                        a.id != b.id || a.position != b.position || a.color != b.color
                    }))
            {
                return Err(format!(
                    "{name} expected {expected} stable particles, got {}",
                    particles.len()
                ));
            }
            if particles.iter().any(|p| {
                p.velocity_aligned != (name == "DirectionalBurstLightweight")
                    || p.age >= p.lifetime
                    || p.position
                        .iter()
                        .chain(&p.velocity)
                        .chain(&p.size)
                        .any(|x| !x.is_finite())
            }) {
                return Err(format!("Invalid {name} particle at {frame}"));
            }
        }
        if name == "DirectionalBurstLightweight" && !particles.is_empty() {
            return Err("Burst did not expire".into());
        }
        eprintln!(
            "Niagara {name} peak={peak} total={total} simulation={:?}",
            start.elapsed()
        );
    }
    Ok(())
}
