use super::{FLevelScriptRuntime, FOverlapShape};
use crate::pawn::controller::FHitResult;
use core_uobject::frame::Value;

#[derive(Default)]
pub(super) struct FComponentOverlaps {
    pairs: std::collections::BTreeSet<(usize, usize)>,
    owners: std::collections::BTreeMap<i32, std::collections::BTreeSet<i32>>,
}

impl FComponentOverlaps {
    /// Expose distinct actor identities even when multiple primitives share the same owner.
    pub fn actors(&self, component: i32) -> impl Iterator<Item = i32> + '_ {
        self.owners.get(&component).into_iter().flatten().copied()
    }

    /// Snapshot both directions before callbacks can query the new contacts.
    fn insert(&mut self, shapes: &[FOverlapShape], left: usize, right: usize) {
        self.pairs.insert((left, right));
        for (a, b) in [(left, right), (right, left)] {
            self.owners
                .entry(shapes[a].component)
                .or_default()
                .insert(shapes[b].actor);
        }
    }
}

impl FLevelScriptRuntime<'_> {
    /// Evaluate oriented trigger boxes after timeline movement and before event dispatch.
    pub(super) fn refresh_overlaps(&mut self, notify: bool) -> Result<(), String> {
        let mut next = FComponentOverlaps::default();
        let mut boxes = Vec::new();
        for (i, shape) in self
            .shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| s.dynamic && self.component_alive(s.actor, s.component))
        {
            let scene = &self
                .actors
                .get(&shape.actor)
                .ok_or("No trigger owner")?
                .data
                .scene;
            let anchor = scene.world(shape.parent).unwrap_or(scene.parent);
            let pose = anchor.child(shape.local, [false; 3]);
            let bounds = super::UBoxComponent {
                extent: shape.extent,
            };
            let radius = shape.extent.iter().map(|v| v * v).sum::<f64>().sqrt();
            boxes.push((i, pose, bounds, radius));
        }
        boxes.sort_by(|a, b| (a.1.translation[0] - a.3).total_cmp(&(b.1.translation[0] - b.3)));
        for (offset, &(i, a, ref first, r)) in boxes.iter().enumerate() {
            for &(j, b, ref second, s) in &boxes[offset + 1..] {
                if b.translation[0] - s > a.translation[0] + r {
                    break;
                }
                if self.shapes[i].actor == self.shapes[j].actor {
                    continue;
                }
                if (a.translation[1] - b.translation[1]).abs() > r + s
                    || (a.translation[2] - b.translation[2]).abs() > r + s
                {
                    continue;
                }
                if first.overlaps(a, second, b) {
                    next.insert(self.shapes, i.min(j), i.max(j));
                }
            }
        }
        let old = std::mem::replace(&mut self.overlaps, next);
        if !notify {
            return Ok(());
        }
        let ends = old
            .pairs
            .difference(&self.overlaps.pairs)
            .map(|&p| (p, false));
        let begins = self
            .overlaps
            .pairs
            .difference(&old.pairs)
            .map(|&p| (p, true));
        let changes: Vec<_> = ends.chain(begins).collect();
        for ((i, j), begin) in changes {
            for (target, other) in [(i, j), (j, i)] {
                self.component_event(target, other, begin)
                    .map_err(|e| format!("Box pair {target}/{other}: {e}"))?;
            }
        }
        Ok(())
    }

    /// Dispatch a component overlap using placed actor and primitive export references.
    fn component_event(&mut self, index: usize, other: usize, begin: bool) -> Result<(), String> {
        let shape = &self.shapes[index];
        if !self.component_alive(shape.actor, shape.component) {
            return Ok(());
        }
        let other = &self.shapes[other];
        let listeners = if begin { &shape.begin } else { &shape.end };
        if listeners.is_empty() {
            return Ok(());
        }
        let mut args = vec![
            Value::Object(shape.component),
            Value::Object(other.actor),
            Value::Object(other.component),
            Value::Int(-1),
        ];
        if begin {
            args.push(Value::Bool(false));
            args.push(Value::Struct("HitResult".into(), FHitResult::pins(None)));
        }
        for listener in listeners.iter().rev() {
            self.process_event(listener.target, &listener.method, &args)
                .map_err(|e| format!("Notify {}: {e}", listener.method))?;
        }
        Ok(())
    }

    /// Expose resolved trigger shapes for level queries.
    pub fn triggers(&self) -> &[FOverlapShape] {
        self.shapes
    }
    /// Read the viewport mode requested by game scripts.
    pub fn view_mode(&self) -> Option<crate::EViewModeIndex> {
        self.view_mode
    }
    /// Reconcile one local pawn with the component overlap sets once per simulation step.
    pub fn update_overlaps(
        &mut self,
        pawn: u64,
        center: [f64; 3],
        radius: f64,
        half_height: f64,
    ) -> Result<usize, String> {
        if !center.iter().all(|v| v.is_finite())
            || radius <= 0.
            || !radius.is_finite()
            || !half_height.is_finite()
            || half_height < radius
        {
            return Err(format!("Invalid pawn {pawn} capsule"));
        }
        self.input.pawn_centers.insert(pawn, center);
        let mut changes = Vec::new();
        for (index, shape) in self.shapes.iter().enumerate() {
            if !self.component_alive(shape.actor, shape.component) {
                self.touching.remove(&(shape.component, pawn));
                continue;
            }
            let touching = shape.overlaps_capsule(center, radius, half_height);
            if self.touching.contains(&(shape.component, pawn)) != touching {
                changes.push((index, touching))
            }
        }
        for &(index, begin) in &changes {
            self.notify(index, pawn, begin)
                .map_err(|e| format!("Pawn {pawn} overlap {index}: {e}"))?
        }
        Ok(changes.len())
    }

    /// Broadcast end notifications when a pawn is removed while touching one or more triggers.
    pub fn clear_overlaps(&mut self, pawn: u64) -> Result<(), String> {
        for i in 0..self.shapes.len() {
            if self.touching.contains(&(self.shapes[i].component, pawn)) {
                self.notify(i, pawn, false)
                    .map_err(|e| format!("End pawn {pawn} overlap: {e}"))?
            }
        }
        self.input.pawn_centers.remove(&pawn);
        Ok(())
    }

    /// Supply the reflected begin or end signature for an unswept contact.
    fn notify(&mut self, index: usize, pawn: u64, begin: bool) -> Result<(), String> {
        let shape = self.shapes.get(index).ok_or("Missing trigger component")?;
        if !self.component_alive(shape.actor, shape.component) {
            return Ok(());
        }
        let key = (shape.component, pawn);
        let delegates = if begin {
            self.touching.insert(key);
            &shape.begin
        } else {
            self.touching.remove(&key);
            &shape.end
        };
        let mut args = vec![
            Value::Object(shape.component),
            Value::ExternalObject("Character".into(), pawn.to_string()),
            Value::ExternalObject("CapsuleComponent".into(), pawn.to_string()),
            Value::Int(-1),
        ];
        if begin {
            args.push(Value::Bool(false));
            args.push(Value::Struct("HitResult".into(), FHitResult::pins(None)));
        }
        for delegate in delegates.iter().rev() {
            self.process_event(delegate.target, &delegate.method, &args)
                .map_err(|e| format!("Overlap callback {}: {e}", delegate.method))?;
        }
        Ok(())
    }
}
