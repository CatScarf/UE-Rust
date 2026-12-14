use super::read_asset;
use std::path::Path;
use ue_engine::{
    anim_blueprint_generated_class::{
        FAnimInstanceProxy, FAnimMovementSnapshot, UAnimBlueprintGeneratedClass, UAnimInstance,
    },
    anim_sequence::UAnimSequence,
    blend_space::UBlendSpace,
    bone_pose::FCSPose,
    skeleton::USkeleton,
};

/// Exercise the baked locomotion graph and automatic transition from the template jump.
pub(super) fn run(project: &Path, file: &Path, skeleton: &USkeleton) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("Animation package: {e}"))?;
    let pkg = core_uobject::package::FPackage::read(&bytes)
        .map_err(|e| format!("Blueprint header: {e}"))?;
    let class = UAnimBlueprintGeneratedClass::read(&bytes, &pkg)
        .map_err(|e| format!("Read animation class: {e}"))?;
    let mut script =
        UAnimInstance::initialize_character(&bytes, &pkg, &class, FAnimMovementSnapshot::default())
            .map_err(|e| format!("Link event graph: {e}"))?;
    let content = project.parent().ok_or("Missing game root")?.join("Content");
    let asset = |name: &str| {
        name.strip_prefix("/Game/")
            .map(|relative| content.join(relative).with_extension("uasset"))
            .ok_or_else(|| format!("Missing mount {name}"))
    };
    let machine = |name: &str| {
        class
            .machines
            .iter()
            .position(|m| m.name == name)
            .ok_or_else(|| format!("Missing machine {name}"))
    };
    let main = machine("Main States").map_err(|e| format!("Main graph: {e}"))?;
    let movement = machine("Locomotion").map_err(|e| format!("Locomotion graph: {e}"))?;
    let state = |id: usize, name: &str| {
        class.machines[id]
            .states
            .iter()
            .position(|s| s.name == name)
            .ok_or_else(|| format!("Missing state {name}"))
    };
    let jump = state(main, "Jump").map_err(|e| format!("Jump state: {e}"))?;
    let falling = state(main, "Fall Loop").map_err(|e| format!("Fall state: {e}"))?;
    let walk = state(movement, "Walk / Run").map_err(|e| format!("Moving state: {e}"))?;
    let land = state(main, "Land").map_err(|e| format!("Landing state: {e}"))?;
    let mut landed = false;
    let mut resumed = false;
    let player = class
        .state_source(movement, walk)
        .map_err(|e| format!("Find movement source: {e}"))?;
    let reference = &skeleton.reference_skeleton;
    let mut instance = FAnimInstanceProxy::bind(
        class,
        reference,
        |name| {
            read_asset(
                &asset(name).map_err(|e| format!("Sequence path: {e}"))?,
                UAnimSequence::read,
            )
            .map_err(|e| format!("Load {name}: {e}"))
        },
        |name| {
            read_asset(
                &asset(name).map_err(|e| format!("Space path: {e}"))?,
                UBlendSpace::read,
            )
            .map_err(|e| format!("Load {name}: {e}"))
        },
    )
    .map_err(|e| format!("Bind locomotion graph: {e}"))?;
    let mut pose = FCSPose::new(reference);
    let mut crossed = false;
    let mut jumped = false;
    let mut fell = false;
    let start = std::time::Instant::now();
    for frame in 0..120 {
        let mut input = FAnimMovementSnapshot::default();
        if (1..84).contains(&frame) {
            input.velocity = [300., 400., 0.];
            input.acceleration = [150., 200., 0.];
        }
        if (30..86).contains(&frame) {
            input.falling = true;
            input.velocity[2] = 420. - 15. * f64::from(frame - 30);
        }
        script
            .update_animation(&mut instance, main, input, 1. / 60.)
            .map_err(|e| format!("Graph frame {frame}: {e}"))?;
        if frame == 10 {
            let [direction, speed] = script
                .blend_input(player)
                .ok_or("No live movement coordinates")?;
            if (speed - 500.).abs() > 1e-4
                || (direction - 400_f64.atan2(300.).to_degrees()).abs() > 1e-4
            {
                return Err(format!(
                    "Incorrect animation coordinates {direction} / {speed}"
                ));
            }
        }
        instance
            .evaluate_machine(main, &mut pose)
            .map_err(|e| format!("Pose {frame}: {e}"))?;
        let (active, _, weights) = instance.state(main).ok_or("Lost main graph")?;
        let (_, _, locomotion) = instance.state(movement).ok_or("Lost movement graph")?;
        crossed |= locomotion[walk] > 0. && locomotion[walk] < 1.;
        jumped |= active == jump;
        landed |= fell && frame >= 86 && active == land && weights[land] > 0.;
        resumed |= landed && active == instance.class.machines[main].initial;
        fell |= active == falling;
        if (weights.iter().sum::<f64>() - 1.).abs() > 1e-6
            || pose
                .component()
                .iter()
                .flat_map(|t| t.translation)
                .any(|v| !v.is_finite())
        {
            return Err(format!("Invalid state blend {frame}"));
        }
    }
    if !crossed || !jumped || !fell || !landed || !resumed {
        return Err(format!(
            "Expected transition sequence: fade={crossed} jump={jumped} fall={fell} land={landed} resumed={resumed}"
        ));
    }
    eprintln!(
        "Animation graph {} nodes={} machines={} frame={:?}",
        instance.class.name,
        instance.class.nodes.len(),
        instance.class.machines.len(),
        start.elapsed() / 120
    );
    Ok(())
}
