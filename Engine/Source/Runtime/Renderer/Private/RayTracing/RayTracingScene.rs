use render_core::FShaderParameters;
use ue_engine::AActor;

type Vector = [f32; 3];
const BUCKETS: usize = 12;

#[derive(Clone, Copy)]
struct Bounds {
    low: Vector,
    high: Vector,
}

impl Bounds {
    const EMPTY: Self = Self {
        low: [f32::INFINITY; 3],
        high: [f32::NEG_INFINITY; 3],
    };

    /// Expand endpoints outwards so rounded section extents still enclose planar triangles.
    fn from_actor(actor: &AActor) -> Self {
        let low = std::array::from_fn(|i| (actor.location[i] - actor.size[i] * 0.5).next_down());
        let high = std::array::from_fn(|i| (actor.location[i] + actor.size[i] * 0.5).next_up());
        Self { low, high }
    }

    /// Merge a child box without converting it through a center-radius representation.
    fn include(&mut self, other: Self) {
        for axis in 0..3 {
            self.low[axis] = self.low[axis].min(other.low[axis]);
            self.high[axis] = self.high[axis].max(other.high[axis]);
        }
    }

    /// Estimate intersections from half the surface area, ignoring empty buckets.
    fn cost(self, count: usize) -> f32 {
        if count == 0 {
            return 0.;
        }
        let [x, y, z] = std::array::from_fn(|i| self.high[i] - self.low[i]);
        (x * y + y * z + x * z) * count as f32
    }
}

struct Instance {
    index: u32,
    center: Vector,
    bounds: Bounds,
}

#[derive(Clone, Copy)]
struct Bin {
    bounds: Bounds,
    count: usize,
}

impl Bin {
    const EMPTY: Self = Self {
        bounds: Bounds::EMPTY,
        count: 0,
    };

    /// Add a child range for the two directional cost scans.
    fn extend(&mut self, other: Self) {
        self.count += other.count;
        self.bounds.include(other.bounds);
    }
}

struct Split {
    axis: usize,
    origin: f32,
    scale: f32,
    divider: usize,
}

impl Split {
    /// Classify a section by its centroid, including the maximum endpoint.
    fn bucket(&self, instance: &Instance) -> usize {
        (((instance.center[self.axis] - self.origin) * self.scale) as usize).min(BUCKETS - 1)
    }

    /// Choose the minimum surface-area cost across all nonempty axis partitions.
    fn choose(items: &[Instance]) -> Option<Self> {
        let mut centers = Bounds::EMPTY;
        for item in items {
            centers.include(Bounds {
                low: item.center,
                high: item.center,
            });
        }
        let mut best = None;
        let mut cost = f32::INFINITY;
        for axis in 0..3 {
            let origin = centers.low[axis];
            let extent = centers.high[axis] - origin;
            if extent <= 0. {
                continue;
            }
            let candidate = Self {
                axis,
                origin,
                scale: BUCKETS as f32 / extent,
                divider: 0,
            };
            let mut bins = [Bin::EMPTY; BUCKETS];
            for item in items {
                let slot = &mut bins[candidate.bucket(item)];
                slot.count += 1;
                slot.bounds.include(item.bounds);
            }
            let mut right = Bin::EMPTY;
            let mut suffix = [0.; BUCKETS];
            for i in (1..BUCKETS).rev() {
                right.extend(bins[i]);
                suffix[i] = right.bounds.cost(right.count);
            }
            let mut left = Bin::EMPTY;
            for i in 1..BUCKETS {
                left.extend(bins[i - 1]);
                if left.count == 0 || left.count == items.len() {
                    continue;
                }
                let current = left.bounds.cost(left.count) + suffix[i];
                if current < cost {
                    best = Some(Self {
                        divider: i,
                        ..candidate
                    });
                    cost = current;
                }
            }
        }
        best
    }

    /// Limit worst-case recursion when many nested sections share a center.
    fn partition(items: &mut [Instance], depth: u32) -> usize {
        if items.len() > 2
            && depth < 32
            && let Some(split) = Self::choose(items)
        {
            let mut middle = 0;
            for i in 0..items.len() {
                if split.bucket(&items[i]) < split.divider {
                    items.swap(i, middle);
                    middle += 1;
                }
            }
            if middle > 0 && middle < items.len() {
                return middle;
            }
        }
        items.len() / 2
    }
}

#[derive(Default)]
pub struct FRayTracingScene {
    previous: Vec<[Vector; 2]>,
    nodes: Vec<[f32; 4]>,
}

impl FRayTracingScene {
    /// Reuse the hierarchy across view changes while preserving the primitive table order.
    pub fn update(&mut self, actors: &[&AActor]) -> Result<bool, String> {
        let bounds = actors.iter().map(|actor| [actor.location, actor.size]);
        if self.previous.iter().copied().eq(bounds.clone()) {
            return Ok(true);
        }
        let mut instances = Vec::with_capacity(actors.len());
        for (index, actor) in actors.iter().enumerate() {
            if actor.size == [0.; 3] {
                continue;
            }
            if actor
                .location
                .iter()
                .chain(&actor.size)
                .any(|v| !v.is_finite())
                || actor.size.iter().any(|v| *v < 0.)
            {
                return Err(format!("Invalid ray tracing bounds at {index}"));
            }
            instances.push(Instance {
                index: u32::try_from(index + 1).map_err(|e| format!("Ray instance index: {e}"))?,
                center: actor.location,
                bounds: Bounds::from_actor(actor),
            });
        }
        let row_count = instances.len().saturating_mul(4).saturating_sub(2);
        if row_count > u32::MAX as usize {
            return Err("Ray tracing hierarchy exceeds shader addresses".into());
        }
        self.nodes.clear();
        self.nodes.reserve(row_count);
        if !instances.is_empty() {
            self.emit(&mut instances, 0);
        }
        self.previous.clear();
        self.previous.extend(bounds);
        Ok(false)
    }

    /// Encode each box with a subtree escape offset and a one-based material batch index.
    fn emit(&mut self, items: &mut [Instance], depth: u32) -> Bounds {
        let first = self.nodes.len();
        self.nodes.extend([[0.; 4]; 2]);
        let (bounds, index) = if let [item] = items {
            (item.bounds, item.index)
        } else {
            let middle = Split::partition(items, depth);
            let (left, right) = items.split_at_mut(middle);
            let mut b = self.emit(left, depth + 1);
            b.include(self.emit(right, depth + 1));
            (b, 0)
        };
        let [x, y, z] = bounds.low;
        self.nodes[first] = [x, y, z, f32::from_bits(self.nodes.len() as u32)];
        let [x, y, z] = bounds.high;
        self.nodes[first + 1] = [x, y, z, f32::from_bits(index)];
        bounds
    }

    /// Count the float4 rows preceding material bytecode.
    pub fn row_count(&self) -> usize {
        self.nodes.len()
    }

    /// Copy the traversal table without changing packed integer fields.
    pub(super) fn upload(&self, data: &mut FShaderParameters) {
        data.append_vectors(&self.nodes);
    }
}
