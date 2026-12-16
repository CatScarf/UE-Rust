use crate::movie_scene_entity_system_directed_graph::FDirectedGraph;
use crate::movie_scene_entity_system_types::ESystemPhase;

/// Registered system node inside UMovieSceneEntitySystemGraph matching UE 6 FMovieSceneEntitySystemGraphNode.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEntitySystemGraphNode {
    pub node_id: u16,
    pub system_name: String,
    pub phase: ESystemPhase,
}

/// Multi-phase system execution graph matching UE 6 FMovieSceneEntitySystemGraph.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEntitySystemGraph {
    pub nodes: Vec<FMovieSceneEntitySystemGraphNode>,
    pub reference_graph: FDirectedGraph,
}

impl FMovieSceneEntitySystemGraph {
    /// Add a system node in `phase` and return its graph node ID.
    pub fn add_system(&mut self, system_name: impl Into<String>, phase: ESystemPhase) -> u16 {
        let node_id = self.reference_graph.allocate_node();
        self.nodes.push(FMovieSceneEntitySystemGraphNode {
            node_id,
            system_name: system_name.into(),
            phase,
        });
        node_id
    }

    /// Add prerequisite edge `upstream -> downstream`.
    pub fn add_prerequisite(&mut self, upstream: u16, downstream: u16) {
        self.reference_graph.make_edge(upstream, downstream);
    }

    /// Compute topological execution order of systems within `phase`.
    pub fn update_execution_order(&self, phase: ESystemPhase) -> Vec<u16> {
        let (mut post, _) = self.reference_graph.depth_first_post_order();
        post.reverse();
        post.into_iter()
            .filter(|&id| {
                self.nodes
                    .get(id as usize)
                    .is_some_and(|n| n.phase == phase)
            })
            .collect()
    }
}
