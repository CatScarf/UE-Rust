use super::{FLevelScriptRuntime, FOverlapShape};
use crate::pawn::controller::FHitResult;
use core_uobject::frame::Value;

impl FLevelScriptRuntime<'_> {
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
        let mut changes = Vec::new();
        for (index, shape) in self.shapes.iter().enumerate() {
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
        Ok(())
    }

    /// Supply the reflected begin or end signature for an unswept contact.
    fn notify(&mut self, index: usize, pawn: u64, begin: bool) -> Result<(), String> {
        let shape = self.shapes.get(index).ok_or("Missing trigger component")?;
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
