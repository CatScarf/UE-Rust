use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::hash::Hash;

/// Provide a graph whose edges are evaluated lazily for one navigation agent.
pub trait Graph {
    type Node: Copy;
    type Key: Eq + Hash;
    /// Identify a node across independently expanded edges.
    fn key(&self, node: Self::Node) -> Self::Key;
    /// Estimate a lower bound on the remaining traversal cost.
    fn heuristic(&self, node: Self::Node) -> f64;
    /// Visit reachable adjacent nodes and their traversal costs.
    fn neighbors(&self, node: Self::Node, visit: impl FnMut(Self::Node, f64));
    /// Test whether this node connects to the exact endpoint.
    fn reached(&self, node: Self::Node) -> bool;
}

struct Record<N> {
    node: N,
    parent: Option<usize>,
    cost: f64,
}

#[derive(PartialEq)]
struct Candidate {
    estimate: f64,
    index: usize,
}

impl Eq for Candidate {}
impl PartialOrd for Candidate {
    /// Use the heap order for all finite search scores.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Candidate {
    /// Prefer lower scores and retain insertion order for equivalent routes.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .estimate
            .total_cmp(&self.estimate)
            .then_with(|| other.index.cmp(&self.index))
    }
}

pub struct FGraphAStar<'a, G> {
    pub graph: &'a G,
    pub max_nodes: usize,
}

impl<G: Graph> FGraphAStar<'_, G> {
    /// Expand the cheapest frontier and reconstruct the route in reverse segment order.
    pub fn find_path(&self, start: G::Node) -> Option<Vec<G::Node>> {
        let graph = self.graph;
        let mut frontier = BinaryHeap::from([Candidate {
            estimate: graph.heuristic(start),
            index: 0,
        }]);
        let mut records = vec![Record {
            node: start,
            parent: None,
            cost: 0.,
        }];
        let mut best = HashMap::from([(graph.key(start), 0)]);
        while let Some(Candidate { index, .. }) = frontier.pop() {
            let Record { node, cost, .. } = records[index];
            if best.get(&graph.key(node)) != Some(&index) {
                continue;
            }
            if graph.reached(node) {
                let mut path = Vec::new();
                let mut cursor = index;
                while let Some(parent) = records[cursor].parent {
                    path.push(records[cursor].node);
                    cursor = parent;
                }
                return Some(path);
            }
            if records.len() >= self.max_nodes {
                continue;
            }
            graph.neighbors(node, |next, step| {
                let key = graph.key(next);
                let trial = cost + step;
                if !trial.is_finite()
                    || step <= 0.
                    || best.get(&key).is_some_and(|&i| records[i].cost <= trial)
                {
                    return;
                }
                let estimate = trial + graph.heuristic(next);
                if !estimate.is_finite() || records.len() >= self.max_nodes {
                    return;
                }
                let id = records.len();
                records.push(Record {
                    node: next,
                    parent: Some(index),
                    cost: trial,
                });
                best.insert(key, id);
                frontier.push(Candidate {
                    index: id,
                    estimate,
                });
            })
        }
        None
    }
}
