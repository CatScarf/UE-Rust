use std::collections::BTreeMap;

/// Identifier of one managed cluster union.
pub type FClusterUnionIndex = i32;
/// Explicit identifier requested for a cluster union.
pub type FClusterUnionExplicitIndex = i32;

/// Operations queued against a cluster union.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EClusterUnionOperation {
    Add,
    AddReleased,
    Remove,
    UpdateChildToParent,
}

/// Timing policy for cluster union operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EClusterUnionOperationTiming {
    Never,
    Defer,
    Immediate,
}

/// Flags controlling cluster union property updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EUpdateClusterUnionPropertiesFlags {
    None = 0,
    RecomputeMassOrientation = 1,
    ForceGenerateConnectionGraph = 2,
    IncrementalGenerateConnectionGraph = 4,
    UpdateKinematicProperties = 8,
    ForceGenerateGeometry = 16,
    IncrementalGenerateGeometry = 32,
    ConnectivityCheck = 64,
    All = 1 | 2 | 8 | 16 | 64,
}

/// Connectivity graph operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EClusterUnionConnectivityOperation {
    Add,
    Remove,
}

/// Geometry operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EClusterUnionGeometryOperation {
    Add,
    Remove,
    Refresh,
}

/// Parameters supplied when creating a cluster union.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FClusterUnionCreationParameters {
    pub explicit_index: FClusterUnionExplicitIndex,
    pub unique_index: Option<u64>,
    pub actor_id: u32,
    pub component_id: u32,
    pub gravity_group_override: i32,
}

impl Default for FClusterUnionCreationParameters {
    /// Construct default cluster union creation parameters.
    fn default() -> Self {
        Self {
            explicit_index: -1,
            unique_index: None,
            actor_id: 0,
            component_id: 0,
            gravity_group_override: -1,
        }
    }
}

/// Per-particle cluster union bookkeeping flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FClusterUnionParticleProperties {
    pub is_auxiliary_particle: bool,
    pub edges_are_generated: bool,
}

/// Cluster union state tracked by the manager.
#[derive(Clone, Debug)]
pub struct FClusterUnion {
    pub internal_cluster: Option<usize>,
    pub children: Vec<usize>,
    pub particle_properties: BTreeMap<usize, FClusterUnionParticleProperties>,
    pub parameters: FClusterUnionCreationParameters,
}

impl FClusterUnion {
    /// Report whether a gravity group override was requested.
    pub fn is_gravity_override_set(&self) -> bool {
        self.parameters.gravity_group_override != -1
    }

    /// Borrow all children of this cluster union.
    pub fn get_children(&self) -> &[usize] {
        &self.children
    }
}

/// Manager of cluster unions and their deferred operations.
#[derive(Clone, Debug, Default)]
pub struct FClusterUnionManager {
    cluster_unions: BTreeMap<FClusterUnionIndex, FClusterUnion>,
    pending_operations: Vec<(FClusterUnionIndex, EClusterUnionOperation, Vec<usize>)>,
    next_index: FClusterUnionIndex,
}

impl FClusterUnionManager {
    /// Construct an empty cluster union manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a cluster union and return its index.
    pub fn create_cluster_union(
        &mut self,
        parameters: FClusterUnionCreationParameters,
    ) -> Result<FClusterUnionIndex, String> {
        let index = if parameters.explicit_index >= 0 {
            parameters.explicit_index
        } else {
            let index = self.next_index;
            self.next_index += 1;
            index
        };
        if self.cluster_unions.contains_key(&index) {
            return Err(format!("Cluster union {index} already exists"));
        }
        self.cluster_unions.insert(
            index,
            FClusterUnion {
                internal_cluster: None,
                children: Vec::new(),
                particle_properties: BTreeMap::new(),
                parameters,
            },
        );
        Ok(index)
    }

    /// Borrow one managed cluster union.
    pub fn get_cluster_union(&self, index: FClusterUnionIndex) -> Option<&FClusterUnion> {
        self.cluster_unions.get(&index)
    }

    /// Borrow every managed cluster union.
    pub fn get_all_cluster_unions(&self) -> &BTreeMap<FClusterUnionIndex, FClusterUnion> {
        &self.cluster_unions
    }

    /// Add one child particle to a cluster union.
    pub fn add_particle_to_cluster_union(
        &mut self,
        index: FClusterUnionIndex,
        particle: usize,
        properties: FClusterUnionParticleProperties,
    ) -> Result<(), String> {
        let cluster_union = self
            .cluster_unions
            .get_mut(&index)
            .ok_or_else(|| format!("Cluster union {index} does not exist"))?;
        if !cluster_union.children.contains(&particle) {
            cluster_union.children.push(particle);
        }
        cluster_union
            .particle_properties
            .insert(particle, properties);
        Ok(())
    }

    /// Remove one child particle from a cluster union.
    pub fn remove_particle_from_cluster_union(
        &mut self,
        index: FClusterUnionIndex,
        particle: usize,
    ) -> Result<bool, String> {
        let cluster_union = self
            .cluster_unions
            .get_mut(&index)
            .ok_or_else(|| format!("Cluster union {index} does not exist"))?;
        cluster_union.particle_properties.remove(&particle);
        let before = cluster_union.children.len();
        cluster_union.children.retain(|&child| child != particle);
        Ok(cluster_union.children.len() != before)
    }

    /// Queue or immediately apply one cluster union operation.
    pub fn queue_operation(
        &mut self,
        index: FClusterUnionIndex,
        operation: EClusterUnionOperation,
        particles: Vec<usize>,
        timing: EClusterUnionOperationTiming,
    ) -> Result<(), String> {
        if !self.cluster_unions.contains_key(&index) {
            return Err(format!("Cluster union {index} does not exist"));
        }
        match timing {
            EClusterUnionOperationTiming::Never => Ok(()),
            EClusterUnionOperationTiming::Defer => {
                self.pending_operations.push((index, operation, particles));
                Ok(())
            }
            EClusterUnionOperationTiming::Immediate => {
                self.apply_operation(index, operation, particles)
            }
        }
    }

    /// Apply all queued cluster union operations in order.
    pub fn flush_pending_operations(&mut self) -> Result<(), String> {
        let pending = std::mem::take(&mut self.pending_operations);
        for (index, operation, particles) in pending {
            self.apply_operation(index, operation, particles)?;
        }
        Ok(())
    }

    /// Return the number of queued cluster union operations.
    pub fn pending_operation_count(&self) -> usize {
        self.pending_operations.len()
    }

    /// Apply one operation to the managed cluster unions.
    fn apply_operation(
        &mut self,
        index: FClusterUnionIndex,
        operation: EClusterUnionOperation,
        particles: Vec<usize>,
    ) -> Result<(), String> {
        match operation {
            EClusterUnionOperation::Add | EClusterUnionOperation::AddReleased => {
                for particle in particles {
                    self.add_particle_to_cluster_union(
                        index,
                        particle,
                        FClusterUnionParticleProperties::default(),
                    )?;
                }
            }
            EClusterUnionOperation::Remove => {
                for particle in particles {
                    self.remove_particle_from_cluster_union(index, particle)?;
                }
            }
            EClusterUnionOperation::UpdateChildToParent => {
                let keys: Vec<FClusterUnionIndex> = self.cluster_unions.keys().copied().collect();
                for particle in particles {
                    for &key in &keys {
                        if key != index {
                            self.remove_particle_from_cluster_union(key, particle)?;
                        }
                    }
                    self.add_particle_to_cluster_union(
                        index,
                        particle,
                        FClusterUnionParticleProperties::default(),
                    )?;
                }
            }
        }
        Ok(())
    }
}
