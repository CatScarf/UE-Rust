use super::{FEffector, FPBIKSolver, FSettings};
use rig_vm::{FRigVMMemory, FRigVMOperand as Arg, FRigVMValue as V};
use ue_core::transform::{FQuat, FTransform};

pub struct FRigUnitPBIK;

/// Resolve one floating-point solver setting by its reflected name.
fn scalar(value: &V, key: &str) -> Result<f64, String> {
    let x = value
        .member(key)
        .and_then(V::float)
        .map_err(|e| format!("PBIK {key}: {e}"))?;
    if !x.is_finite() {
        return Err(format!("Invalid PBIK {key}"));
    }
    Ok(f64::from(x))
}

impl FRigUnitPBIK {
    /// Read a native transform stored in a control rig value.
    pub fn transform(v: &V) -> Result<FTransform, String> {
        let translation = v
            .member("Translation")
            .and_then(V::vector)
            .map_err(|e| format!("Translation: {e}"))?;
        let scale = v
            .member("Scale3D")
            .and_then(V::vector)
            .map_err(|e| format!("Scale: {e}"))?;
        let q = v.member("Rotation").map_err(|e| format!("Rotation: {e}"))?;
        let [x, y, z] = q.vector().map_err(|e| format!("Quaternion vector: {e}"))?;
        let V::Double(w) = q
            .member("W")
            .map_err(|e| format!("Quaternion scalar: {e}"))?
        else {
            return Err("Missing quaternion W".into());
        };
        Ok(FTransform {
            translation,
            scale,
            rotation: FQuat([x, y, z, *w]),
        })
    }

    /// Bind the pinned-root, unconstrained-joint permutation of the full body solver.
    fn settings(v: &V, root: usize) -> Result<FSettings, String> {
        if !matches!(v.member("bAllowStretch")?, V::Bool(false))
            || !matches!(v.member("SubIterations")?, V::Int(0))
            || v.member("RootBehavior")?.name()?.rsplit("::").next() != Some("PinToInput")
        {
            return Err("Expected pinned root without stretch or sub-solves".into());
        }
        let V::Int(iterations) = v.member("Iterations")? else {
            return Err("Invalid iterations".into());
        };
        if !(1..=1024).contains(iterations) {
            return Err(format!("PBIK iterations {iterations}"));
        }
        Ok(FSettings {
            root,
            iterations: *iterations as usize,
            mass_multiplier: scalar(v, "MassMultiplier")?,
            max_angle: scalar(v, "MaxAngle")?.to_radians(),
            relaxation: scalar(v, "OverRelaxation")?,
        })
    }

    /// Resolve a leaf pin in the current hierarchy without changing imported bone indices.
    fn effector(v: &V, find: &impl Fn(&str) -> Result<usize, String>) -> Result<FEffector, String> {
        let name = v.member("Bone")?.name()?;
        if scalar(v, "PinRotation")? != 1.
            || scalar(v, "RotationAlpha")? != 1.
            || scalar(v, "PullChainAlpha")? != 0.
        {
            return Err(format!(
                "Unsupported partial rotation or chain pull on {name}"
            ));
        }
        Ok(FEffector {
            bone: find(name).map_err(|e| format!("Effector: {e}"))?,
            target: Self::transform(v.member("Transform")?)
                .map_err(|e| format!("Goal {name}: {e}"))?,
            alpha: scalar(v, "PositionAlpha")?,
            strength: scalar(v, "StrengthAlpha")?,
        })
    }

    /// Evaluate a RigVM full-body solve against the current global hierarchy.
    pub fn execute(
        memory: &FRigVMMemory,
        args: &[Arg],
        pose: &mut [FTransform],
        parents: &[Option<usize>],
        find: impl Fn(&str) -> Result<usize, String>,
    ) -> Result<(), String> {
        let &[root, effectors, _, limits, excluded, settings, _, _] = args else {
            return Err("Invalid PBIK signature".into());
        };
        for handle in [limits, excluded] {
            if !matches!(memory.get(handle)?,V::Array(list) if list.is_empty()) {
                return Err("Unsupported bone limits or exclusions".into());
            }
        }
        let root = find(memory.get(root)?.name()?).map_err(|e| format!("Solver root: {e}"))?;
        let s =
            Self::settings(memory.get(settings)?, root).map_err(|e| format!("Settings: {e}"))?;
        let V::Array(items) = memory.get(effectors)? else {
            return Err("Missing PBIK effectors".into());
        };
        let goals = items
            .iter()
            .map(|v| Self::effector(v, &find))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Goals: {e}"))?;
        if goals.is_empty() || root >= pose.len() || goals.iter().any(|g| g.bone >= pose.len()) {
            return Err("Invalid solver hierarchy".into());
        }
        let mut solver = FPBIKSolver::build(pose, parents, &goals, &s)
            .map_err(|e| format!("Build chain: {e}"))?;
        solver.solve(&s);
        solver
            .apply(pose, parents, &goals)
            .map_err(|e| format!("Update solved bones: {e}"))
    }
}
