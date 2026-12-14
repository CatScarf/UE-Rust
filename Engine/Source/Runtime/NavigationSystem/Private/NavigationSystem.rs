#[path = "../../AIModule/Public/GraphAStar.rs"]
mod graph;
use graph::{FGraphAStar, Graph};
use ue_core::transform::FVector;
use ue_engine::{UWorld, character_movement::UCharacterMovementComponent};

pub struct FPathFindingQuery<'a> {
    pub world: &'a UWorld,
    pub agent: &'a UCharacterMovementComponent,
    pub goal: FVector,
}

impl FPathFindingQuery<'_> {
    /// Measure the projected travel cost on the ground plane.
    fn distance(a: FVector, b: FVector) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    /// Follow a horizontal chord with capsule clearance and continuous floor support.
    fn project(&self, from: FVector, to: FVector) -> Option<FVector> {
        let length = Self::distance(from, to);
        if length <= f64::EPSILON {
            return Some(from);
        }
        let dir = [(to[0] - from[0]) / length, (to[1] - from[1]) / length, 0.];
        let agent = self.agent;
        let count = (length / agent.radius).ceil() as usize;
        if count > 4096 {
            return None;
        }
        let span = length / count as f64;
        let mut position = from;
        for _ in 0..count {
            let height = agent.max_step_height;
            let rise = agent
                .sweep_at(self.world, position, [0., 0., 1.], height)
                .map_or(height, |h| h.distance.max(0.));
            position[2] += rise;
            if agent.sweep_at(self.world, position, dir, span).is_some() {
                return None;
            }
            position[0] += dir[0] * span;
            position[1] += dir[1] * span;
            let floor = agent.sweep_at(
                self.world,
                position,
                [0., 0., -1.],
                rise + height + UCharacterMovementComponent::FLOOR_MAX,
            )?;
            if !agent.walkable(floor) {
                return None;
            }
            position[2] += UCharacterMovementComponent::FLOOR_TARGET - floor.distance;
        }
        Some(position)
    }

    /// Require the destination surface to match the projected floor, including stacked geometry.
    fn connects(&self, start: FVector, end: FVector) -> bool {
        self.project(start, end).is_some_and(|p| {
            (p[2] - end[2] - self.agent.half_height).abs()
                <= self.agent.max_step_height + UCharacterMovementComponent::FLOOR_MAX
        })
    }

    /// Search loaded collision geometry where baked navigation tiles are unavailable.
    pub fn find_path(&self) -> Option<Vec<FVector>> {
        let start = self.agent.position;
        if self.connects(start, self.goal) {
            return Some(Vec::new());
        }
        let solver = FGraphAStar {
            graph: self,
            max_nodes: 1024,
        };
        let nodes = solver.find_path(start)?;
        let mut result = Vec::new();
        let mut anchor = start;
        let mut limit = nodes.len();
        while limit > 0 {
            let index = (0..limit).find(|&i| self.connects(anchor, self.feet(nodes[i])))?;
            anchor = nodes[index];
            result.push(self.feet(anchor));
            limit = index;
        }
        result.reverse();
        Some(result)
    }

    /// Convert the collision center to the character's navigation origin.
    fn feet(&self, mut pos: FVector) -> FVector {
        pos[2] -= self.agent.half_height;
        pos
    }
}

impl Graph for FPathFindingQuery<'_> {
    type Node = FVector;
    type Key = [i64; 3];
    /// Keep separate vertical layers at each horizontal sample.
    fn key(&self, node: FVector) -> Self::Key {
        std::array::from_fn(|i| {
            ((node[i] - self.agent.position[i]) / self.agent.radius).round() as i64
        })
    }

    /// Use horizontal distance as a lower bound on supported travel.
    fn heuristic(&self, node: FVector) -> f64 {
        Self::distance(node, self.goal)
    }

    /// Expand only finite chords traversable by the moving capsule.
    fn neighbors(&self, node: FVector, mut visit: impl FnMut(FVector, f64)) {
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let end = [
                    node[0] + f64::from(dx) * self.agent.radius,
                    node[1] + f64::from(dy) * self.agent.radius,
                    node[2],
                ];
                if let Some(p) = self.project(node, end) {
                    visit(p, Self::distance(node, p).hypot(p[2] - node[2]))
                }
            }
        }
    }

    /// Join the exact goal once it lies within the current neighborhood.
    fn reached(&self, node: FVector) -> bool {
        self.heuristic(node) <= self.agent.radius * 2. && self.connects(node, self.goal)
    }
}
