use crate::cluster_creation_parameters::EConnectionMethod;
use crate::pbd_clustered_particles::{FClusterId, FConnectivityEdge};

/// Destruction query options used when gathering a cluster's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FClusterDestoryParameters {
    pub return_internal_only: bool,
}

impl Default for FClusterDestoryParameters {
    /// Construct the upstream default that keeps internal children only.
    fn default() -> Self {
        Self {
            return_internal_only: true,
        }
    }
}

/// One fracture event produced by the clustering evolution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FClusterBreakingEvent {
    pub particle: usize,
    pub old_parent: Option<usize>,
    pub new_cluster_id: i32,
    pub strain: f64,
}

/// Internal node state indexed by clustered particle index.
#[derive(Clone, Debug)]
struct FClusterNode {
    particle: usize,
    parent: Option<usize>,
    children: Vec<usize>,
    connectivity: Vec<FConnectivityEdge>,
    damage_threshold: f64,
    external_strain: f64,
    strain: f64,
    cluster_id: FClusterId,
    anchored: bool,
    active: bool,
}

/// Rigid clustering evolution with connection strain and fracture processing.
#[derive(Clone, Debug)]
pub struct FRigidClustering {
    nodes: Vec<FClusterNode>,
    cluster_connection_factor: f64,
    generate_breaking_data: bool,
    connection_method: EConnectionMethod,
    breaking_events: Vec<FClusterBreakingEvent>,
    next_cluster_id: i32,
}

impl Default for FRigidClustering {
    /// Construct an empty clustering evolution.
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            cluster_connection_factor: 1.,
            generate_breaking_data: false,
            connection_method: EConnectionMethod::MinimalSpanningSubsetDelaunayTriangulation,
            breaking_events: Vec::new(),
            next_cluster_id: 1,
        }
    }
}

impl FRigidClustering {
    /// Construct an empty clustering evolution.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one clustered particle with its damage threshold.
    pub fn add_cluster_node(
        &mut self,
        particle: usize,
        damage_threshold: f64,
    ) -> Result<usize, String> {
        if self.nodes.iter().any(|node| node.particle == particle) {
            return Err(format!("Cluster particle {particle} already exists"));
        }
        if !damage_threshold.is_finite() || damage_threshold < 0. {
            return Err(format!(
                "Invalid cluster damage threshold {damage_threshold}"
            ));
        }
        let cluster_id = self.next_cluster_id;
        self.next_cluster_id += 1;
        self.nodes.push(FClusterNode {
            particle,
            parent: None,
            children: Vec::new(),
            connectivity: Vec::new(),
            damage_threshold,
            external_strain: 0.,
            strain: 0.,
            cluster_id: FClusterId {
                id: Some(cluster_id as usize),
            },
            anchored: false,
            active: true,
        });
        Ok(self.nodes.len() - 1)
    }

    /// Make one node a direct child of a cluster node.
    pub fn add_child(&mut self, parent_cluster: usize, child: usize) -> Result<(), String> {
        if parent_cluster >= self.nodes.len() || child >= self.nodes.len() {
            return Err("Cluster child references a missing node".into());
        }
        if parent_cluster == child {
            return Err("Cluster cannot be its own child".into());
        }
        if !self.nodes[parent_cluster].active || !self.nodes[child].active {
            return Err("Cluster node is inactive".into());
        }
        if self.nodes[child].parent.is_some() {
            return Err("Cluster child already has a parent".into());
        }
        let mut cursor = Some(parent_cluster);
        while let Some(index) = cursor {
            if index == child {
                return Err("Cluster hierarchy would contain a cycle".into());
            }
            cursor = self.nodes[index].parent;
        }
        self.nodes[child].parent = Some(parent_cluster);
        self.nodes[parent_cluster].children.push(child);
        Ok(())
    }

    /// Create a bidirectional connectivity edge between two sibling nodes.
    pub fn create_node_connection(
        &mut self,
        left: usize,
        right: usize,
        strain: f32,
    ) -> Result<(), String> {
        if left >= self.nodes.len() || right >= self.nodes.len() || left == right {
            return Err("Cluster connection requires two distinct nodes".into());
        }
        if !strain.is_finite() || strain < 0. {
            return Err(format!("Invalid cluster connection strain {strain}"));
        }
        if self.nodes[left]
            .connectivity
            .iter()
            .any(|edge| edge.sibling == right)
        {
            return Err("Cluster connection already exists".into());
        }
        self.nodes[left]
            .connectivity
            .push(FConnectivityEdge::new(right, strain));
        self.nodes[right]
            .connectivity
            .push(FConnectivityEdge::new(left, strain));
        Ok(())
    }

    /// Remove the bidirectional connection between two nodes.
    pub fn remove_node_connection(&mut self, left: usize, right: usize) -> Result<bool, String> {
        if left >= self.nodes.len() || right >= self.nodes.len() {
            return Err("Cluster connection references a missing node".into());
        }
        let left_removed = self.nodes[left]
            .connectivity
            .iter()
            .position(|edge| edge.sibling == right)
            .map(|index| self.nodes[left].connectivity.remove(index))
            .is_some();
        let right_removed = self.nodes[right]
            .connectivity
            .iter()
            .position(|edge| edge.sibling == left)
            .map(|index| self.nodes[right].connectivity.remove(index))
            .is_some();
        Ok(left_removed || right_removed)
    }

    /// Return the parent particle of one clustered particle.
    pub fn get_parent(&self, particle: usize) -> Result<Option<usize>, String> {
        let index = self.node_index(particle)?;
        Ok(self.nodes[index]
            .parent
            .map(|parent| self.nodes[parent].particle))
    }

    /// Return the direct child particles of one clustered particle.
    pub fn get_children(&self, particle: usize) -> Result<Vec<usize>, String> {
        let index = self.node_index(particle)?;
        Ok(self.nodes[index]
            .children
            .iter()
            .map(|&child| self.nodes[child].particle)
            .collect())
    }

    /// Return the connectivity edges of one clustered particle.
    pub fn get_connectivity(&self, particle: usize) -> Result<&[FConnectivityEdge], String> {
        let index = self.node_index(particle)?;
        Ok(&self.nodes[index].connectivity)
    }

    /// Return every cluster node that currently has children.
    pub fn get_children_map(&self) -> Vec<(usize, Vec<usize>)> {
        self.nodes
            .iter()
            .filter(|node| node.active && !node.children.is_empty())
            .map(|node| {
                (
                    node.particle,
                    node.children
                        .iter()
                        .map(|&child| self.nodes[child].particle)
                        .collect(),
                )
            })
            .collect()
    }

    /// Return the current cluster identifier of one particle.
    pub fn get_cluster_id(&self, particle: usize) -> Result<FClusterId, String> {
        let index = self.node_index(particle)?;
        Ok(self.nodes[index].cluster_id)
    }

    /// Return all tracked cluster particle indices.
    pub fn get_particles(&self) -> Vec<usize> {
        self.nodes.iter().map(|node| node.particle).collect()
    }

    /// Set the factor transferring parent strain to child nodes.
    pub fn set_cluster_connection_factor(&mut self, factor: f64) -> Result<(), String> {
        if !factor.is_finite() || factor < 0. {
            return Err(format!("Invalid cluster connection factor {factor}"));
        }
        self.cluster_connection_factor = factor;
        Ok(())
    }

    /// Return the configured cluster connection factor.
    pub fn get_cluster_connection_factor(&self) -> f64 {
        self.cluster_connection_factor
    }

    /// Select the cluster connection graph generation method.
    pub fn set_cluster_union_connection_type(&mut self, method: EConnectionMethod) {
        self.connection_method = method;
    }

    /// Return the selected connection graph generation method.
    pub fn get_cluster_union_connection_type(&self) -> EConnectionMethod {
        self.connection_method
    }

    /// Enable or disable fracture event recording.
    pub fn set_generate_cluster_breaking(&mut self, generate: bool) {
        self.generate_breaking_data = generate;
    }

    /// Report whether fracture events are recorded.
    pub fn get_do_generate_breaking_data(&self) -> bool {
        self.generate_breaking_data
    }

    /// Clear recorded fracture events.
    pub fn reset_all_cluster_breakings(&mut self) {
        self.breaking_events.clear();
    }

    /// Borrow recorded fracture events.
    pub fn get_breaking_events(&self) -> &[FClusterBreakingEvent] {
        &self.breaking_events
    }

    /// Set the external strain applied to one clustered particle.
    pub fn set_external_strain(&mut self, particle: usize, strain: f64) -> Result<(), String> {
        if !strain.is_finite() || strain < 0. {
            return Err(format!("Invalid external strain {strain}"));
        }
        let index = self.node_index(particle)?;
        self.nodes[index].external_strain = strain;
        Ok(())
    }

    /// Return the external strain of one clustered particle.
    pub fn get_external_strain(&self, particle: usize) -> Result<f64, String> {
        let index = self.node_index(particle)?;
        Ok(self.nodes[index].external_strain)
    }

    /// Mark one clustered particle as anchored.
    pub fn set_anchored(&mut self, particle: usize, anchored: bool) -> Result<(), String> {
        let index = self.node_index(particle)?;
        self.nodes[index].anchored = anchored;
        Ok(())
    }

    /// Return the accumulated strain of one clustered particle.
    pub fn get_strain(&self, particle: usize) -> Result<f64, String> {
        let index = self.node_index(particle)?;
        Ok(self.nodes[index].strain)
    }

    /// Propagate strain through the hierarchy and fracture overstrained connections.
    pub fn run_clustering_step(&mut self) -> Result<Vec<FClusterBreakingEvent>, String> {
        self.propagate_strain();
        self.breaking_events.clear();
        let mut events = Vec::new();
        self.release_damage_threshold_nodes(&mut events);
        self.break_connectivity_and_split(&mut events)?;
        if self.generate_breaking_data {
            self.breaking_events = events.clone();
        }
        Ok(events)
    }

    /// Resolve one particle index into its internal node index.
    fn node_index(&self, particle: usize) -> Result<usize, String> {
        self.nodes
            .iter()
            .position(|node| node.particle == particle)
            .ok_or_else(|| format!("Cluster particle {particle} does not exist"))
    }

    /// Propagate external strain down the hierarchy using the connection factor.
    fn propagate_strain(&mut self) {
        for node in &mut self.nodes {
            node.strain = node.external_strain;
        }
        for _ in 0..self.nodes.len() {
            let mut changed = false;
            for index in 0..self.nodes.len() {
                let Some(parent) = self.nodes[index].parent else {
                    continue;
                };
                let inherited = self.nodes[parent].strain * self.cluster_connection_factor;
                let next = self.nodes[index].external_strain.max(inherited);
                if (next - self.nodes[index].strain).abs() > 1e-12 {
                    self.nodes[index].strain = next;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Detach every unanchored node whose strain reached its damage threshold.
    fn release_damage_threshold_nodes(&mut self, events: &mut Vec<FClusterBreakingEvent>) {
        let candidates: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                node.parent.is_some()
                    && !node.anchored
                    && node.damage_threshold > 0.
                    && node.strain >= node.damage_threshold
            })
            .map(|(index, _)| index)
            .collect();
        for index in candidates {
            self.release_from_parent(index, events);
        }
    }

    /// Remove broken edges and split each cluster into surviving components.
    fn break_connectivity_and_split(
        &mut self,
        events: &mut Vec<FClusterBreakingEvent>,
    ) -> Result<(), String> {
        for cluster_index in 0..self.nodes.len() {
            if !self.nodes[cluster_index].active || self.nodes[cluster_index].children.is_empty() {
                continue;
            }
            let children = self.nodes[cluster_index].children.clone();
            let mut broken = Vec::new();
            for &child in &children {
                let child_strain = self.nodes[child].strain;
                for edge in &self.nodes[child].connectivity {
                    if children.contains(&edge.sibling)
                        && child_strain >= edge.strain as f64
                        && !broken
                            .iter()
                            .any(|&(left, right)| left == edge.sibling && right == child)
                    {
                        broken.push((child, edge.sibling));
                    }
                }
            }
            if broken.is_empty() {
                continue;
            }
            for (left, right) in broken {
                self.remove_node_connection(left, right)?;
            }
            let components = self.connected_components(&children);
            if components.len() <= 1 {
                continue;
            }
            let keep_component = components
                .iter()
                .position(|component| component.iter().any(|&child| self.nodes[child].anchored))
                .unwrap_or(0);
            for (component_index, component) in components.into_iter().enumerate() {
                if component_index == keep_component {
                    continue;
                }
                for child in component {
                    self.release_from_parent(child, events);
                }
            }
        }
        Ok(())
    }

    /// Compute connected components among the children using surviving edges.
    fn connected_components(&self, children: &[usize]) -> Vec<Vec<usize>> {
        let mut visited = vec![false; self.nodes.len()];
        let mut components = Vec::new();
        for &start in children {
            if visited[start] {
                continue;
            }
            let mut component = Vec::new();
            let mut stack = vec![start];
            visited[start] = true;
            while let Some(index) = stack.pop() {
                component.push(index);
                for edge in &self.nodes[index].connectivity {
                    if children.contains(&edge.sibling) && !visited[edge.sibling] {
                        visited[edge.sibling] = true;
                        stack.push(edge.sibling);
                    }
                }
            }
            components.push(component);
        }
        components
    }

    /// Release one child node from its parent and assign it a fresh cluster identifier.
    fn release_from_parent(&mut self, child_index: usize, events: &mut Vec<FClusterBreakingEvent>) {
        let Some(parent_index) = self.nodes[child_index].parent else {
            return;
        };
        let strain = self.nodes[child_index].strain;
        self.nodes[parent_index]
            .children
            .retain(|&index| index != child_index);
        for edge in self.nodes[child_index].connectivity.clone() {
            let sibling = edge.sibling;
            self.nodes[sibling]
                .connectivity
                .retain(|candidate| candidate.sibling != child_index);
        }
        self.nodes[child_index].connectivity.clear();
        let new_cluster_id = self.next_cluster_id;
        self.next_cluster_id += 1;
        self.nodes[child_index].parent = None;
        self.nodes[child_index].cluster_id = FClusterId {
            id: Some(new_cluster_id as usize),
        };
        events.push(FClusterBreakingEvent {
            particle: self.nodes[child_index].particle,
            old_parent: Some(self.nodes[parent_index].particle),
            new_cluster_id,
            strain,
        });
    }
}
