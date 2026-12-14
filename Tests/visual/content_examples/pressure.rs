use ue_engine::{
    EViewModeIndex,
    blueprint_generated_class::{FLevelScriptBindings, FLevelScriptRuntime},
    local_light::ULocalLightComponent,
};

/// Locate a serialized trigger and test capsule response at a standing pawn's center.
fn stand(runtime: &FLevelScriptRuntime<'_>, actor: i32) -> Result<[f64; 3], String> {
    let trigger = runtime
        .triggers()
        .iter()
        .find(|shape| shape.actor == actor)
        .ok_or_else(|| format!("No trigger on {actor}"))?;
    let mut p = trigger.pose.translation;
    p[2] += 75.;
    if !trigger.overlaps_capsule(p, 40., 100.) {
        return Err(format!(
            "Inactive trigger {actor} extent={:?} pawn={}",
            trigger.extent, trigger.overlaps_pawn
        ));
    }
    Ok(p)
}

/// Snapshot all three gear orientations, including the reverse-driven pair.
fn gears(runtime: &FLevelScriptRuntime<'_>) -> Result<[[f64; 4]; 3], String> {
    let mut result = [[0.; 4]; 3];
    for (id, q) in [277, 278, 279].into_iter().zip(&mut result) {
        *q = runtime
            .component_transform(id)
            .ok_or_else(|| format!("No gear {id}"))?
            .rotation
            .0;
    }
    Ok(result)
}

/// Exercise sparse overlap broadcasts, array writeback, timeline completion and interface dispatch.
pub fn run(
    bindings: &FLevelScriptBindings,
    initial: &[ULocalLightComponent],
) -> Result<(), String> {
    let mut lights = initial.to_vec();
    let mut runtime = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Create trigger runtime: {e}"))?;
    let plate = stand(&runtime, 32).map_err(|e| format!("Gear button: {e}"))?;
    let visual = stand(&runtime, 36).map_err(|e| format!("View button: {e}"))?;
    let before = gears(&runtime).map_err(|e| format!("Initial gears: {e}"))?;
    for (id, count) in [(0, 1), (0, 0), (1, 1)] {
        let changed = runtime
            .update_overlaps(id, plate, 40., 100.)
            .map_err(|e| format!("Contact {id}: {e}"))?;
        if changed != count {
            return Err(format!("Unexpected overlap transitions {changed}"));
        }
    }
    runtime
        .tick(0.25)
        .map_err(|e| format!("Enable gears: {e}"))?;
    runtime
        .clear_overlaps(0)
        .map_err(|e| format!("Leave first: {e}"))?;
    runtime
        .tick(0.25)
        .map_err(|e| format!("Rotate gears: {e}"))?;
    let moving = gears(&runtime).map_err(|e| format!("Moving gears: {e}"))?;
    for (a, b) in before.iter().zip(moving) {
        let angle = 2.
            * a.iter()
                .zip(b)
                .map(|(x, y)| x * y)
                .sum::<f64>()
                .abs()
                .min(1.)
                .acos()
                .to_degrees();
        if (angle - 20.).abs() > 0.01 {
            return Err(format!("Unexpected gear angle {angle}"));
        }
    }
    runtime
        .clear_overlaps(1)
        .map_err(|e| format!("Release pressure: {e}"))?;
    runtime.tick(0.25).map_err(|e| format!("Stop gears: {e}"))?;
    let stopped = gears(&runtime).map_err(|e| format!("Stopped gears: {e}"))?;
    if stopped == moving {
        return Err("First release stopped the gears".into());
    }
    runtime
        .update_overlaps(0, visual, 40., 100.)
        .map_err(|e| format!("Enter view toggle: {e}"))?;
    runtime
        .tick(0.25)
        .map_err(|e| format!("Switch view: {e}"))?;
    if gears(&runtime).map_err(|e| format!("Check stopped gears: {e}"))? != stopped
        || runtime.view_mode() != Some(EViewModeIndex::Unlit)
    {
        return Err("Gear stop or unlit mode missing".into());
    }
    runtime
        .clear_overlaps(0)
        .map_err(|e| format!("Leave view toggle: {e}"))?;
    runtime
        .tick(0.25)
        .map_err(|e| format!("Restore view: {e}"))?;
    if runtime.view_mode() != Some(EViewModeIndex::Lit) {
        return Err("View did not return to Lit".into());
    }
    eprintln!("Welcome Timeline pressure gears=3 overlapping=2 restored=Lit");
    Ok(())
}
