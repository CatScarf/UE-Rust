use navigation_system as query;
use ue_core::transform::FVector;
use ue_engine::character_movement::UCharacterMovementComponent;
use ue_engine::pawn::APawn;

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum EPathFollowingResult {
    #[default]
    Idle,
    Moving,
    Success,
    Aborted,
    Blocked,
    Invalid,
}

#[derive(Default)]
pub struct UPathFollowingComponent {
    pub destination: Option<FVector>,
    pub result: EPathFollowingResult,
    corners: Vec<FVector>,
    pending: bool,
    reset_velocity: bool,
    samples: std::collections::VecDeque<FVector>,
    elapsed: f64,
}

impl UPathFollowingComponent {
    /// Abort the active move without interrupting unrelated keyboard input.
    pub fn abort(&mut self) {
        if self.destination.is_some() {
            self.finish(EPathFollowingResult::Aborted)
        }
    }

    /// Drop the active route and clear velocity at the next movement update.
    fn finish(&mut self, result: EPathFollowingResult) {
        self.result = result;
        self.destination = None;
        self.pending = false;
        self.reset_velocity = true;
        self.corners.clear();
    }

    /// Replace the current goal with a world-space point on a traversable surface.
    pub fn request(&mut self, goal: FVector) -> Result<(), String> {
        if !goal.iter().all(|v| v.is_finite()) {
            return Err("Nonfinite goal".into());
        }
        self.destination = Some(goal);
        self.result = EPathFollowingResult::Moving;
        self.pending = true;
        self.corners.clear();
        self.samples.clear();
        self.elapsed = 0.;
        Ok(())
    }

    /// Inspect remaining intermediate points in traversal order.
    pub fn corners(&self) -> impl Iterator<Item = &FVector> {
        self.corners.iter().rev()
    }

    /// Detect blocked moves from the spread of recent navigation locations.
    fn blocked(&mut self, feet: FVector, dt: f64) -> bool {
        self.elapsed += dt;
        if self.elapsed < 0.5 {
            return false;
        }
        self.elapsed %= 0.5;
        if self.samples.len() == 10 {
            self.samples.pop_front();
        }
        self.samples.push_back(feet);
        if self.samples.len() < 10 {
            return false;
        }
        let center: FVector =
            std::array::from_fn(|i| self.samples.iter().map(|p| p[i]).sum::<f64>() / 10.);
        self.samples.iter().all(|p| {
            p.iter()
                .zip(center)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f64>()
                <= 100.
        })
    }

    /// Rebuild the agent route on demand and consume reached corners before steering.
    fn target(
        &mut self,
        world: &ue_engine::UWorld,
        movement: &UCharacterMovementComponent,
        feet: FVector,
        dt: f64,
    ) -> Option<FVector> {
        let goal = self.destination?;
        let reached = |p: FVector, radius: f64| {
            (p[0] - feet[0]).hypot(p[1] - feet[1]) <= radius
                && (p[2] - feet[2]).abs() <= movement.half_height
        };
        if reached(goal, movement.radius) {
            self.finish(EPathFollowingResult::Success);
            return None;
        }
        if self.pending {
            self.pending = false;
            let query = query::FPathFindingQuery {
                world,
                agent: movement,
                goal,
            };
            let Some(route) = query.find_path() else {
                self.finish(EPathFollowingResult::Invalid);
                return None;
            };
            self.corners = route;
        }
        if self.blocked(feet, dt) {
            self.finish(EPathFollowingResult::Blocked);
            return None;
        }
        let step = movement.velocity[0].hypot(movement.velocity[1]) * dt;
        while self
            .corners
            .last()
            .is_some_and(|&p| reached(p, (movement.radius * 0.05).max(step)))
        {
            self.corners.pop();
        }
        Some(self.corners.last().copied().unwrap_or(goal))
    }

    /// Follow the next path segment with character acceleration and final-segment braking.
    pub fn tick(
        &mut self,
        world: &ue_engine::UWorld,
        pawn: &mut APawn,
        movement: &mut UCharacterMovementComponent,
        dt: f64,
    ) {
        if self.destination.is_none() && !self.reset_velocity {
            return;
        }
        let mut feet = movement.position;
        feet[2] -= movement.half_height;
        let goal = self.target(world, movement, feet, dt);
        if std::mem::take(&mut self.reset_velocity) {
            movement.velocity[..2].fill(0.)
        }
        let Some(target) = goal else { return };
        let delta: FVector = std::array::from_fn(|i| target[i] - feet[i]);
        let distance = delta[0].hypot(delta[1]).hypot(delta[2]);
        if distance > f64::EPSILON {
            let braking = movement.braking_deceleration_walking;
            let speed = movement.max_walk_speed;
            let scale = if self.corners.is_empty() && speed > 0. && braking > 0. {
                (distance * 2. * braking / speed.powi(2)).min(1.)
            } else {
                1.
            };
            pawn.add_movement_input(delta.map(|x| x / distance), scale as f32, false);
        }
    }
}
