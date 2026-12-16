use crate::cluster::{FCluster, FClusterSettings};
use crate::graph_partitioner::FGraphPartitioner;
use std::array::from_fn;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FClusterRef(u32);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FClusterGroupIndex(u32);

pub struct FClusterGroup {
    pub children: Vec<FClusterRef>,
    pub parents: Vec<FClusterRef>,
    pub parent_lod_error: f32,
    pub mip_level: u32,
    pub root: bool,
}

struct FClusterNode {
    data: FCluster,
    mip: u32,
    error: f32,
    producing_group: Option<FClusterGroupIndex>,
    consuming_group: Option<FClusterGroupIndex>,
}

pub struct FClusterDAG {
    nodes: Vec<FClusterNode>,
    groups: Vec<FClusterGroup>,
    pub total_bounds: [[f32; 3]; 2],
    pub root: FClusterRef,
}

impl FClusterDAG {
    /// Read geometry using the stable index assigned when its mip was published.
    pub fn cluster(&self, id: FClusterRef) -> Option<&FCluster> {
        self.nodes.get(id.0 as usize).map(|v| &v.data)
    }

    /// Return the group whose reduction produced the specified parent.
    pub fn generating_group(&self, id: FClusterRef) -> Option<&FClusterGroup> {
        let index = self.nodes.get(id.0 as usize)?.producing_group?;
        self.groups.get(index.0 as usize)
    }

    /// Return the next coarser group or the root sentinel for a cluster.
    pub fn group(&self, id: FClusterRef) -> Option<&FClusterGroup> {
        let index = self.nodes.get(id.0 as usize)?.consuming_group?;
        self.groups.get(index.0 as usize)
    }

    /// Visit clusters in leaf-to-root allocation order.
    pub fn clusters(&self) -> impl ExactSizeIterator<Item = (FClusterRef, &FCluster)> {
        self.nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (FClusterRef(i as u32), &node.data))
    }

    /// Add every child bound before testing for a terminal level.
    fn include_level(&mut self, level: &[FClusterRef]) {
        for id in level {
            let b = self.nodes[id.0 as usize].data.bounds;
            self.total_bounds[0] = from_fn(|i| self.total_bounds[0][i].min(b[0][i]));
            self.total_bounds[1] = from_fn(|i| self.total_bounds[1][i].max(b[1][i]));
        }
    }

    /// Reduce a triangle group and retry at two fewer triangles per parent on overflow.
    fn reduce_group(
        &self,
        level: &[FClusterRef],
        settings: FClusterSettings,
    ) -> Result<(Vec<FCluster>, f32), String> {
        let children: Vec<_> = level
            .iter()
            .map(|id| &self.nodes[id.0 as usize].data)
            .collect();
        let count = children
            .iter()
            .map(|c| c.mesh.triangles.len())
            .sum::<usize>();
        let max_parents = count.div_ceil(256);
        let mut goal = 126;
        loop {
            let merged = FCluster::merge(&children)
                .map_err(|e| format!("Merge {} child clusters: {e}", level.len()))?;
            let (reduced, error) = merged
                .simplify_triangles(settings, goal * max_parents as u32, 0., 0)
                .map_err(|e| format!("Reduce group at target {goal}: {e}"))?;
            if reduced.mesh.triangles.len() <= 128 {
                let parent = FCluster::new(reduced.mesh, reduced.format, reduced.external_edges)
                    .map_err(|e| format!("Rebuild parent bounds: {e}"))?;
                return Ok((vec![parent], error));
            }
            if max_parents > 1 {
                let ranges = FGraphPartitioner::partition(&reduced, 124, 128)
                    .map_err(|e| format!("Partition parent triangles: {e}"))?;
                if ranges.len() <= max_parents {
                    let parents = reduced
                        .split(&ranges)
                        .map_err(|e| format!("Build parent clusters: {e}"))?;
                    return Ok((parents, error));
                }
            }
            goal -= 2;
            if goal <= 64 {
                return Err(format!("Unable to fit group in {max_parents} parents"));
            }
        }
    }

    /// Publish a complete level with monotonic errors and stable bidirectional links.
    fn publish(
        &mut self,
        children: Vec<FClusterRef>,
        parents: Vec<FCluster>,
        error: f32,
    ) -> Vec<FClusterRef> {
        let id = FClusterGroupIndex(self.groups.len() as u32);
        let mut mip = 0;
        let mut inherited = 0f32;
        for child in &children {
            let node = &mut self.nodes[child.0 as usize];
            node.consuming_group = Some(id);
            inherited = inherited.max(node.error);
            mip = mip.max(node.mip);
        }
        let parent_lod_error = inherited.max(error);
        let mut next = Vec::with_capacity(parents.len());
        for data in parents {
            next.push(FClusterRef(self.nodes.len() as u32));
            self.nodes.push(FClusterNode {
                data,
                mip: mip + 1,
                error: parent_lod_error,
                producing_group: Some(id),
                consuming_group: None,
            });
        }
        self.groups.push(FClusterGroup {
            children,
            parents: next.clone(),
            parent_lod_error,
            mip_level: mip,
            root: false,
        });
        next
    }

    /// Construct leaf partitions and reduce them through the complete single-group hierarchy.
    pub fn build(mesh: FCluster, settings: FClusterSettings) -> Result<Self, String> {
        let partitions = FGraphPartitioner::partition(&mesh, 124, 128)
            .map_err(|e| format!("Partition leaf triangles: {e}"))?;
        let leaves = mesh
            .split(&partitions)
            .map_err(|e| format!("Create leaf clusters: {e}"))?;
        Self::reduce_mesh(leaves, settings).map_err(|e| format!("Build cluster hierarchy: {e}"))
    }

    /// Reduce a prepartitioned mesh with at most one triangle group per level.
    pub fn reduce_mesh(leaves: Vec<FCluster>, settings: FClusterSettings) -> Result<Self, String> {
        if leaves.is_empty()
            || leaves.len() > 32
            || leaves.iter().any(|leaf| leaf.mesh.triangles.len() > 128)
        {
            return Err("Triangle reduction requires one to 32 nonempty leaf clusters of at most 128 triangles".into());
        }
        let mut level: Vec<_> = (0..leaves.len() as u32).map(FClusterRef).collect();
        let nodes = leaves
            .into_iter()
            .map(|data| FClusterNode {
                data,
                mip: 0,
                error: 0.,
                producing_group: None,
                consuming_group: None,
            })
            .collect();
        let mut dag = Self {
            nodes,
            groups: Vec::new(),
            total_bounds: [[f32::MAX; 3], [-f32::MAX; 3]],
            root: level[0],
        };
        loop {
            dag.include_level(&level);
            if level.len() == 1 {
                break;
            }
            let (parents, error) = dag
                .reduce_group(&level, settings)
                .map_err(|e| format!("Reduce mesh level {}: {e}", dag.groups.len()))?;
            level = dag.publish(level, parents, error);
        }
        dag.root = level[0];
        let node = &mut dag.nodes[dag.root.0 as usize];
        node.data.external_edges.fill(0);
        node.consuming_group = Some(FClusterGroupIndex(dag.groups.len() as u32));
        dag.groups.push(FClusterGroup {
            children: level,
            parents: Vec::new(),
            parent_lod_error: 1e10,
            mip_level: node.mip,
            root: true,
        });
        Ok(dag)
    }
}
