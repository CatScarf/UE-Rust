/// Directed graph edge `(from_node -> to_node)` matching UE 6 FDirectedGraph::FDirectionalEdge.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FDirectionalEdge {
    pub from_node: u16,
    pub to_node: u16,
}

/// Directed acyclic system dependency graph matching UE 6 FDirectedGraph.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FDirectedGraph {
    pub num_nodes: usize,
    pub edges: Vec<FDirectionalEdge>,
}

impl FDirectedGraph {
    /// Allocate a new node ID.
    pub fn allocate_node(&mut self) -> u16 {
        let id = self.num_nodes as u16;
        self.num_nodes += 1;
        id
    }

    /// Add a directed edge `from_node -> to_node`.
    pub fn make_edge(&mut self, from_node: u16, to_node: u16) {
        let edge = FDirectionalEdge { from_node, to_node };
        if !self.edges.contains(&edge) {
            self.edges.push(edge);
        }
    }

    /// Return outgoing neighbor node IDs from `node`.
    pub fn edges_from(&self, node: u16) -> Vec<u16> {
        self.edges
            .iter()
            .filter(|e| e.from_node == node)
            .map(|e| e.to_node)
            .collect()
    }

    /// Compute post-order DFS traversal matching UE 6 FDirectedGraph::FDepthFirstSearch.
    pub fn depth_first_post_order(&self) -> (Vec<u16>, bool) {
        let mut visited = vec![false; self.num_nodes];
        let mut visiting = vec![false; self.num_nodes];
        let mut post_nodes = Vec::with_capacity(self.num_nodes);
        let mut has_cycle = false;

        fn dfs(
            graph: &FDirectedGraph,
            node: u16,
            visited: &mut [bool],
            visiting: &mut [bool],
            post_nodes: &mut Vec<u16>,
            has_cycle: &mut bool,
        ) {
            let idx = node as usize;
            visiting[idx] = true;
            for next in graph.edges_from(node) {
                let ni = next as usize;
                if ni >= visited.len() {
                    continue;
                }
                if visiting[ni] {
                    *has_cycle = true;
                    continue;
                }
                if !visited[ni] {
                    visited[ni] = true;
                    dfs(graph, next, visited, visiting, post_nodes, has_cycle);
                }
            }
            visiting[idx] = false;
            post_nodes.push(node);
        }

        for n in 0..self.num_nodes {
            if !visited[n] {
                visited[n] = true;
                dfs(
                    self,
                    n as u16,
                    &mut visited,
                    &mut visiting,
                    &mut post_nodes,
                    &mut has_cycle,
                );
            }
        }
        (post_nodes, has_cycle)
    }
}
