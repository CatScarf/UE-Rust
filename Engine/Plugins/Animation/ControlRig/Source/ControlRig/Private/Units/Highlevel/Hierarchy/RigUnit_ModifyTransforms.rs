use super::{Arg, FControlRigExecuteContext, Memory, V};
use ue_core::transform::FTransform;

impl FControlRigExecuteContext<'_> {
    /// Resolve case-insensitive FName bone keys without confusing controls or null elements with bones.
    fn bone(&self, key: &V) -> Result<usize, String> {
        let kind = key.member("Type")?.name()?;
        if !kind.ends_with("::Bone") {
            return Err(format!("Expected a bone, got {kind}"));
        }
        let name = key.member("Name")?.name()?;
        self.indices
            .get(&name.to_ascii_lowercase())
            .copied()
            .ok_or_else(|| format!("Unknown hierarchy item {name}"))
    }

    /// Export a current global transform in the reflected representation used by VM paths.
    pub(super) fn get_transform(&self, m: &mut Memory, args: &[Arg]) -> Result<(), String> {
        let &[item, space, initial, out, _] = args else {
            return Err("Invalid GetTransform signature".into());
        };
        if !m.get(space)?.name()?.ends_with("::GlobalSpace") || m.get(initial)? != &V::Bool(false) {
            return Err("Expected current global transform".into());
        }
        let t = self.pose[self.bone(m.get(item)?)?];
        let value = V::Struct(
            [
                ("Rotation".into(), V::coordinates(t.rotation.0)),
                ("Translation".into(), V::coordinates(t.translation)),
                ("Scale3D".into(), V::coordinates(t.scale)),
            ]
            .into(),
        );
        m.set(out, value)
            .map_err(|e| format!("Write transform: {e}"))
    }

    /// Carry a modified parent through all descendants without changing their local animation.
    fn replace(&mut self, index: usize, next: FTransform) {
        let old = self.pose[index];
        self.pose[index] = next;
        for child in index + 1..self.pose.len() {
            let mut parent = self.parents[child];
            while let Some(p) = parent {
                if p == index {
                    self.pose[child] = next.child(self.pose[child].relative_to(old), [false; 3]);
                    break;
                }
                if p < index {
                    break;
                }
                parent = self.parents[p]
            }
        }
    }

    /// Apply full-weight additive global adjustments in the authored array order.
    pub(super) fn modify(&mut self, m: &Memory, args: &[Arg]) -> Result<(), String> {
        let &[items, weight, min, max, mode, _] = args else {
            return Err("Invalid ModifyTransforms signature".into());
        };
        if !m.get(mode)?.name()?.ends_with("::AdditiveGlobal") {
            return Err("Unsupported transform mode".into());
        }
        let low = m.get(min)?.float()?;
        let high = m.get(max)?.float()?;
        let w = m.get(weight)?.float()?;
        if w <= low {
            return Ok(());
        }
        if w < high {
            return Err("Partial additive transform weight".into());
        }
        let V::Array(items) = m.get(items)? else {
            return Err("No transform array".into());
        };
        for item in items {
            let index = self.bone(item.member("Item")?)?;
            let offset = pbik::FRigUnitPBIK::transform(item.member("Transform")?)
                .map_err(|e| format!("Offset: {e}"))?;
            self.replace(index, offset.child(self.pose[index], [false; 3]));
            self.stats.adjustments += 1;
        }
        Ok(())
    }
}
