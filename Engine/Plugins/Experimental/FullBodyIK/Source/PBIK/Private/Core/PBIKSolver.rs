#[path = "PBIKBody.rs"]
mod body;
#[path = "PBIKConstraint.rs"]
mod constraint;
#[path = "PBIKDebug.rs"]
pub mod debug;
#[path = "../PBIK.rs"]
pub mod pbik_module;
#[path = "../RigUnit_PBIK.rs"]
mod unit;
use body::FRigidBody;
use constraint::{FJointConstraint, FPinConstraint};
pub use debug::{FDebugDraw, FDebugLine};
pub use pbik_module::{FPBIKModule, LOG_PBIK_SOLVER_CATEGORY};
use ue_core::transform::FTransform;
pub use unit::FRigUnitPBIK;

type Point = [f64; 3];

/// Sum two component-space vectors.
fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}
/// Calculate a relative attachment displacement.
fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
/// Scale a constraint correction.
fn mul(a: Point, k: f64) -> Point {
    a.map(|x| x * k)
}
/// Return the Euclidean magnitude of a solver vector.
fn length(a: Point) -> f64 {
    a[0].hypot(a[1]).hypot(a[2])
}

struct FSettings {
    root: usize,
    iterations: usize,
    mass_multiplier: f64,
    max_angle: f64,
    relaxation: f64,
}

struct FEffector {
    bone: usize,
    target: FTransform,
    strength: f64,
    alpha: f64,
}

pub struct FPBIKSolver {
    bodies: Vec<FRigidBody>,
    pins: Vec<FPinConstraint>,
    joints: Vec<FJointConstraint>,
    leaves: Vec<(usize, usize, Point)>,
}

impl FPBIKSolver {
    /// Build the union of effector paths and preserve the input length of each chain.
    fn build(
        pose: &[FTransform],
        parents: &[Option<usize>],
        goals: &[FEffector],
        s: &FSettings,
    ) -> Result<Self, String> {
        if pose.len() != parents.len()
            || parents
                .iter()
                .enumerate()
                .any(|(i, p)| p.is_some_and(|parent| parent >= i))
        {
            return Err("Invalid PBIK parent order".into());
        }
        let mut children = vec![Vec::new(); pose.len()];
        let mut lengths = Vec::with_capacity(goals.len());
        let mut depth = vec![0; pose.len()];
        for (i, parent) in parents.iter().enumerate() {
            if let Some(p) = parent {
                depth[i] = depth[*p] + 1
            }
        }
        for goal in goals {
            let mut bone = goal.bone;
            let mut distance = 0.;
            while bone != s.root {
                let parent = parents[bone].ok_or("Effector does not descend from solver root")?;
                if !children[parent].contains(&bone) {
                    children[parent].push(bone)
                }
                distance += length(sub(pose[bone].translation, pose[parent].translation));
                bone = parent;
            }
            lengths.push(distance)
        }
        let mut bodies: Vec<_> = children
            .iter()
            .enumerate()
            .filter(|(_, v)| !v.is_empty())
            .map(|(i, c)| FRigidBody::new(i, c, pose, s))
            .collect();
        bodies.sort_by_key(|b| std::cmp::Reverse(depth[b.bone]));
        let mut lookup = vec![None; pose.len()];
        for (i, b) in bodies.iter().enumerate() {
            lookup[b.bone] = Some(i)
        }
        let mut joints = Vec::new();
        for (child, b) in bodies.iter().enumerate() {
            if b.bone == s.root {
                continue;
            }
            let parent = parents[b.bone]
                .and_then(|p| lookup[p])
                .ok_or("Missing parent body")?;
            let start = bodies[parent].local(pose[b.bone].translation);
            joints.push(FJointConstraint {
                parent,
                child,
                start,
                end: b.pivot,
            })
        }
        let mut solver = Self {
            bodies,
            joints,
            pins: Vec::new(),
            leaves: Vec::new(),
        };
        for (goal, distance) in goals.iter().zip(lengths) {
            if lookup[goal.bone].is_some() {
                return Err("Non-leaf PBIK effector".into());
            }
            let body = parents[goal.bone]
                .and_then(|p| lookup[p])
                .ok_or("Missing pin body")?;
            let start = pose[goal.bone].translation;
            let root = pose[s.root].translation;
            let desired = add(start, mul(sub(goal.target.translation, start), goal.alpha));
            let delta = sub(desired, root);
            let reach = length(delta);
            let target = if reach > distance {
                add(root, mul(delta, distance / reach))
            } else {
                desired
            };
            let offset = solver.bodies[body].local(start);
            solver.pins.push(FPinConstraint {
                body,
                offset,
                goal: target,
                strength: goal.strength,
            });
            solver.leaves.push((goal.bone, body, offset));
        }
        Ok(solver)
    }

    /// Solve pin and joint constraints in descending depth, then progressively remove stretch.
    fn solve(&mut self, settings: &FSettings) {
        for iteration in 0..settings.iterations {
            for pin in &self.pins {
                pin.solve(&mut self.bodies, settings)
            }
            for joint in &self.joints {
                joint.solve(&mut self.bodies, settings)
            }
            let amount = (2. * (iteration + 1) as f64 / settings.iterations as f64).min(1.);
            for joint in self.joints.iter().rev() {
                joint.remove_stretch(&mut self.bodies, amount)
            }
        }
    }

    /// Commit body pivots, pinned rotations and inherited transforms for unconnected descendants.
    fn apply(
        &self,
        pose: &mut [FTransform],
        parents: &[Option<usize>],
        goals: &[FEffector],
    ) -> Result<(), String> {
        let mut output = pose.to_vec();
        let mut changed = vec![false; pose.len()];
        for b in &self.bodies {
            output[b.bone].translation = b.point(b.pivot);
            output[b.bone].rotation = b.rotation;
            changed[b.bone] = true
        }
        for (&(bone, body, offset), goal) in self.leaves.iter().zip(goals) {
            output[bone].translation = self.bodies[body].point(offset);
            output[bone].rotation = goal.target.rotation;
            changed[bone] = true
        }
        for (i, parent) in parents.iter().enumerate() {
            if !changed[i]
                && let Some(p) = *parent
                && changed[p]
            {
                output[i] = output[p].child(pose[i].relative_to(pose[p]), [false; 3]);
                changed[i] = true
            }
            if !output[i]
                .translation
                .iter()
                .chain(&output[i].rotation.0)
                .all(|v| v.is_finite())
            {
                return Err(format!("Nonfinite PBIK transform {i}"));
            }
        }
        pose.copy_from_slice(&output);
        Ok(())
    }

    /// Collect component-space debug line segments for solved joints and pin goals.
    pub fn collect_debug_lines(&self, out_lines: &mut Vec<FDebugLine>) {
        for joint in &self.joints {
            let parent_pt = self.bodies[joint.parent].point(joint.start);
            let child_pt = self.bodies[joint.child].point(joint.end);
            out_lines.push(FDebugLine::new(parent_pt, child_pt));
        }
        for pin in &self.pins {
            let attach_pt = self.bodies[pin.body].point(pin.offset);
            out_lines.push(FDebugLine::new(attach_pt, pin.goal));
        }
    }
}
