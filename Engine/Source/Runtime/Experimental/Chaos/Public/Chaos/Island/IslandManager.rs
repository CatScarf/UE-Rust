use std::collections::{BTreeMap, HashMap};

use ue_core::transform::FVector;

use crate::particle_handle::FPBDRigidParticles;

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Find the representative of a union-find set with path compression.
fn find_root(parent: &mut [usize], index: usize) -> usize {
    let mut root = index;
    while parent[root] != root {
        root = parent[root];
    }
    let mut current = index;
    while parent[current] != current {
        let next = parent[current];
        parent[current] = root;
        current = next;
    }
    root
}

/// Join two union-find sets while keeping the smaller index as representative.
fn union_sets(parent: &mut [usize], left: usize, right: usize) {
    let left_root = find_root(parent, left);
    let right_root = find_root(parent, right);
    if left_root == right_root {
        return;
    }
    if left_root < right_root {
        parent[right_root] = left_root;
    } else {
        parent[left_root] = right_root;
    }
}

/// Connected group of dynamic particles that sleep and wake together.
#[derive(Clone, Debug)]
pub struct FPBDIsland {
    pub particles: Vec<usize>,
    pub sleeping: bool,
    pub sleep_time: f64,
}

/// Island builder and sleep timer driven by contact connectivity and speeds.
#[derive(Clone, Debug)]
pub struct FPBDIslandManager {
    islands: Vec<FPBDIsland>,
    linear_threshold: f64,
    angular_threshold: f64,
    wake_delay: f64,
}

impl FPBDIslandManager {
    /// Construct a manager with linear and angular sleep speed thresholds.
    pub fn new(
        linear_threshold: f64,
        angular_threshold: f64,
        wake_delay: f64,
    ) -> Result<Self, String> {
        let manager = Self {
            islands: Vec::new(),
            linear_threshold,
            angular_threshold,
            wake_delay,
        };
        manager.validate_parameters()?;
        Ok(manager)
    }

    /// Validate the speed thresholds and wake delay.
    fn validate_parameters(&self) -> Result<(), String> {
        if !self.linear_threshold.is_finite()
            || self.linear_threshold < 0.
            || !self.angular_threshold.is_finite()
            || self.angular_threshold < 0.
            || !self.wake_delay.is_finite()
            || self.wake_delay < 0.
        {
            return Err(format!(
                "Invalid sleep thresholds {} and {}, delay {}",
                self.linear_threshold, self.angular_threshold, self.wake_delay
            ));
        }
        Ok(())
    }

    /// Return the linear sleep speed threshold.
    pub fn linear_threshold(&self) -> f64 {
        self.linear_threshold
    }

    /// Return the angular sleep speed threshold.
    pub fn angular_threshold(&self) -> f64 {
        self.angular_threshold
    }

    /// Return the time a slow island must remain slow before sleeping.
    pub fn wake_delay(&self) -> f64 {
        self.wake_delay
    }

    /// Replace the sleep thresholds and wake delay.
    pub fn set_parameters(
        &mut self,
        linear_threshold: f64,
        angular_threshold: f64,
        wake_delay: f64,
    ) -> Result<(), String> {
        self.linear_threshold = linear_threshold;
        self.angular_threshold = angular_threshold;
        self.wake_delay = wake_delay;
        self.validate_parameters()
    }

    /// Borrow the islands produced by the most recent rebuild.
    pub fn islands(&self) -> &[FPBDIsland] {
        &self.islands
    }

    /// Rebuild island connectivity from static and dynamic contact pairs.
    pub fn rebuild(
        &mut self,
        particles: &FPBDRigidParticles,
        contacts: &[(usize, usize)],
    ) -> Result<(), String> {
        let count = particles.len();
        let mut parent: Vec<usize> = (0..count).collect();
        for &(left, right) in contacts {
            if left >= count || right >= count {
                return Err(format!(
                    "Sleep contact pair ({left}, {right}) exceeds particle count {count}"
                ));
            }
            let left_particle = particles
                .get(left)
                .ok_or_else(|| format!("Sleep contact references missing particle {left}"))?;
            let right_particle = particles
                .get(right)
                .ok_or_else(|| format!("Sleep contact references missing particle {right}"))?;
            if left_particle.is_dynamic() && right_particle.is_dynamic() {
                union_sets(&mut parent, left, right);
            }
        }
        let mut previous_times: HashMap<usize, f64> = HashMap::new();
        for island in &self.islands {
            for &index in &island.particles {
                previous_times.insert(index, island.sleep_time);
            }
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for index in 0..count {
            let particle = particles
                .get(index)
                .ok_or_else(|| format!("Missing particle {index} while building islands"))?;
            if !particle.is_dynamic() {
                continue;
            }
            let root = find_root(&mut parent, index);
            groups.entry(root).or_default().push(index);
        }
        let mut islands = Vec::with_capacity(groups.len());
        for members in groups.into_values() {
            let sleep_time = members
                .iter()
                .filter_map(|index| previous_times.get(index).copied())
                .fold(0., f64::max);
            let sleeping = members.iter().all(|&index| {
                particles
                    .get(index)
                    .is_some_and(|particle| particle.sleeping)
            });
            islands.push(FPBDIsland {
                particles: members,
                sleeping,
                sleep_time,
            });
        }
        self.islands = islands;
        Ok(())
    }

    /// Advance sleep timers and put slow islands to sleep or wake moving ones.
    pub fn update(&mut self, particles: &mut FPBDRigidParticles, dt: f64) -> Result<(), String> {
        if !dt.is_finite() || dt < 0. {
            return Err(format!("Invalid sleep time step {dt}"));
        }
        for island in &mut self.islands {
            let all_sleeping = island.particles.iter().all(|&index| {
                particles
                    .get(index)
                    .is_some_and(|particle| particle.sleeping)
            });
            if island.sleeping && all_sleeping {
                continue;
            }
            if island.sleeping {
                for &index in &island.particles {
                    if let Some(particle) = particles.get_mut(index) {
                        particle.wake();
                    }
                }
                island.sleeping = false;
                island.sleep_time = 0.;
            }
            let mut all_slow = true;
            for &index in &island.particles {
                let particle = particles
                    .get(index)
                    .ok_or_else(|| format!("Sleep island references missing particle {index}"))?;
                if magnitude(particle.linear_velocity) > self.linear_threshold
                    || magnitude(particle.angular_velocity) > self.angular_threshold
                {
                    all_slow = false;
                    break;
                }
            }
            if !all_slow {
                island.sleep_time = 0.;
                for &index in &island.particles {
                    if let Some(particle) = particles.get_mut(index) {
                        particle.wake();
                    }
                }
                island.sleeping = false;
                continue;
            }
            island.sleep_time += dt;
            if island.sleep_time >= self.wake_delay {
                for &index in &island.particles {
                    if let Some(particle) = particles.get_mut(index) {
                        particle.sleep();
                    }
                }
                island.sleeping = true;
            } else {
                for &index in &island.particles {
                    if let Some(particle) = particles.get_mut(index) {
                        particle.wake();
                    }
                }
                island.sleeping = false;
            }
        }
        Ok(())
    }
}
