use ue_core::transform::FTransform;
use ue_engine::{UBookMark, UWorld};

enum FTransaction {
    Transform(usize, FTransform),
    Bookmark(usize, Option<UBookMark>),
}

#[derive(Default)]
pub struct UTransBuffer {
    pending: Option<(usize, FTransform)>,
    entries: Vec<FTransaction>,
    cursor: usize,
}

impl UTransBuffer {
    /// Keep the original pose across all mouse samples in the same gesture.
    pub fn track(&mut self, index: usize, pose: FTransform) {
        self.pending.get_or_insert((index, pose));
    }

    /// Commit a completed move without consuming redo history for a stationary drag.
    pub fn end(&mut self, world: &mut UWorld) {
        if let Some((index, before)) = self.pending.take() {
            if let Some(after) = world
                .partition
                .as_ref()
                .and_then(|p| p.transforms.get(index))
                && (before.rotation.0 != after.rotation.0
                    || before.translation != after.translation
                    || before.scale != after.scale)
            {
                self.record(FTransaction::Transform(index, before));
            }
            world.modified = self.cursor != 0;
        }
    }

    /// Save the previous slot only if the bookmark actually changes.
    pub fn bookmark(
        &mut self,
        index: usize,
        slot: &mut Option<UBookMark>,
        next: Option<UBookMark>,
    ) -> bool {
        let pose = |b: UBookMark| (b.location, b.rotation);
        if slot.map(pose) == next.map(pose) {
            return false;
        }
        self.record(FTransaction::Bookmark(index, std::mem::replace(slot, next)));
        true
    }

    /// Discard the redo branch once the user has made a new edit.
    fn record(&mut self, change: FTransaction) {
        self.entries.truncate(self.cursor);
        self.entries.push(change);
        self.cursor += 1;
    }

    /// Exchange the stored state with the live state before advancing the history cursor.
    pub fn apply(&mut self, world: &mut UWorld, redo: bool) -> Result<(), String> {
        self.end(world);
        let index = if redo {
            self.cursor
        } else if self.cursor > 0 {
            self.cursor - 1
        } else {
            return Ok(());
        };
        let Some(change) = self.entries.get_mut(index) else {
            return Ok(());
        };
        Self::exchange(world, change).map_err(|e| format!("Apply transaction {index}: {e}"))?;
        self.cursor = index + usize::from(redo);
        world.modified = self.cursor != 0;
        Ok(())
    }

    /// Restore an in-progress transform without truncating the redo branch.
    pub fn cancel(&mut self, world: &mut UWorld) -> Result<(), String> {
        if let Some((i, start)) = self.pending {
            Self::exchange(world, &mut FTransaction::Transform(i, start))
                .map_err(|e| format!("Cancel actor {i} drag: {e}"))?;
            self.pending = None;
            world.modified = self.cursor != 0;
        }
        Ok(())
    }

    /// Swap the saved state with its live counterpart, including derived bounds.
    fn exchange(world: &mut UWorld, change: &mut FTransaction) -> Result<(), String> {
        match change {
            FTransaction::Bookmark(i, saved) => {
                let slot = world
                    .bookmarks
                    .get_mut(*i)
                    .ok_or_else(|| format!("Missing bookmark {i}"))?;
                std::mem::swap(saved, slot);
            }
            FTransaction::Transform(i, saved) => {
                let partition = world
                    .partition
                    .as_mut()
                    .ok_or("No active map for transform")?;
                let pose = partition
                    .transforms
                    .get_mut(*i)
                    .ok_or_else(|| format!("Missing actor {i}"))?;
                let actor = world
                    .actors
                    .get_mut(*i)
                    .ok_or_else(|| format!("Missing actor bounds {i}"))?;
                if let Some(scene) = &mut world.geometry {
                    if let Some(instance) = scene.components.get_mut(*i).and_then(Option::as_mut) {
                        instance
                            .transform(*pose, *saved)
                            .map_err(|e| format!("Restore actor {i}: {e}"))?;
                        actor.location = instance.center;
                        actor.size = instance.size;
                    }
                } else {
                    let desc = &partition.actors[*i];
                    let bounds = if partition.runtime_bounds {
                        &desc.runtime
                    } else {
                        &desc.editor
                    };
                    let (center, size) = bounds
                        .as_ref()
                        .map_or((saved.translation, [0.; 3]), |b| b.world_box(*saved));
                    actor.location = center.map(|x| x as f32);
                    actor.size = size.map(|x| x as f32);
                }
                std::mem::swap(saved, pose);
            }
        }
        Ok(())
    }
}
