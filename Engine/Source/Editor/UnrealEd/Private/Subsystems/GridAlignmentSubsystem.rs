use ue_core::transform::FTransform;

#[derive(Default, Clone, Copy)]
pub struct UGridAlignmentSubsystem {
    custom: Option<FTransform>,
    pub enabled: bool,
    pub picking: bool,
}

impl UGridAlignmentSubsystem {
    /// Preserve the chosen frame while alignment is temporarily disabled.
    pub fn offset(self) -> Option<FTransform> {
        self.custom.filter(|_| self.enabled)
    }

    /// Adopt an actor's origin and orientation without scaling the grid intervals.
    pub fn align(&mut self, mut transform: FTransform) {
        transform.scale = [1.; 3];
        self.custom = Some(transform);
        self.enabled = true;
        self.picking = false;
    }

    /// Consume viewport picks until an actor with a world transform is hit.
    pub fn pick(&mut self, world: &ue_engine::UWorld, hit: Option<usize>) -> bool {
        if !self.picking {
            return false;
        }
        if let Some(i) = hit
            && let Some(actor) = world.actors.get(i)
        {
            let pose = world
                .partition
                .as_ref()
                .and_then(|p| p.transforms.get(i))
                .copied()
                .unwrap_or_else(|| FTransform {
                    translation: actor.location.map(f64::from),
                    rotation: ue_core::transform::FQuat([0., 0., 0., 1.]),
                    scale: [1.; 3],
                });
            self.align(pose);
        }
        true
    }
}
