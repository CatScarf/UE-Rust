use std::collections::{BTreeMap, BTreeSet};

/// Directed edge from a source vertex to a destination vertex.
pub type FDirectedEdge = (i32, i32);

/// Children list for one vertex in a directed tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FDirectedTreeElement {
    pub children: Vec<i32>,
}

/// Directed tree keyed by source vertex.
pub type FDirectedTree = BTreeMap<i32, FDirectedTreeElement>;

/// Strongly connected subgraph of a directed graph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FStronglyConnectedComponent {
    pub vertices: Vec<i32>,
    pub edges: Vec<FDirectedEdge>,
}

#[derive(Clone, Debug, Default)]
struct FDepthFirstSortInfo {
    temporary_mark: bool,
    permanent_mark: bool,
    children: Vec<i32>,
}

/// Directed graph traversal and sorting algorithms.
pub struct FDirectedGraphAlgo;

impl FDirectedGraphAlgo {
    /// Build a directed tree from an edge list.
    pub fn build_directed_tree(in_edges: &[FDirectedEdge], out_tree: &mut FDirectedTree) {
        for &(source, destination) in in_edges {
            let element = out_tree.entry(source).or_default();
            if !element.children.contains(&destination) {
                element.children.push(destination);
            }
        }
    }

    /// Build a transpose directed tree by reversing every edge.
    pub fn build_transpose_directed_tree(in_edges: &[FDirectedEdge], out_tree: &mut FDirectedTree) {
        for &(source, destination) in in_edges {
            let element = out_tree.entry(destination).or_default();
            if !element.children.contains(&source) {
                element.children.push(source);
            }
        }
    }

    /// Visit a tree in depth-first order until the visitor prunes children.
    pub fn depth_first_traversal(
        in_initial_vertex: i32,
        in_tree: &FDirectedTree,
        mut in_visit_func: impl FnMut(i32) -> bool,
    ) {
        let mut stack = vec![in_initial_vertex];
        let mut visited = BTreeSet::new();
        while let Some(current_vertex) = stack.pop() {
            if visited.contains(&current_vertex) {
                continue;
            }
            let visit_children = in_visit_func(current_vertex);
            visited.insert(current_vertex);
            if visit_children && let Some(element) = in_tree.get(&current_vertex) {
                stack.extend(element.children.iter().copied());
            }
        }
    }

    /// Visit a tree in breadth-first order until the visitor prunes children.
    pub fn breadth_first_traversal(
        in_initial_vertex: i32,
        in_tree: &FDirectedTree,
        mut in_visit_func: impl FnMut(i32) -> bool,
    ) {
        let mut queue = vec![in_initial_vertex];
        let mut visited = BTreeSet::new();
        let mut cursor = 0usize;
        while cursor < queue.len() {
            let current_vertex = queue[cursor];
            cursor += 1;
            if visited.contains(&current_vertex) {
                continue;
            }
            let visit_children = in_visit_func(current_vertex);
            visited.insert(current_vertex);
            if visit_children && let Some(element) = in_tree.get(&current_vertex) {
                queue.extend(element.children.iter().copied());
            }
        }
    }

    /// Sort vertices topologically with a depth-first traversal.
    pub fn depth_first_topological_sort(
        in_unique_vertices: &[i32],
        in_unique_edges: &[FDirectedEdge],
        out_vertex_order: &mut Vec<i32>,
    ) -> bool {
        let mut sort_infos: BTreeMap<i32, FDepthFirstSortInfo> = BTreeMap::new();
        for &vertex in in_unique_vertices {
            sort_infos.entry(vertex).or_default();
        }
        for &(source, destination) in in_unique_edges {
            let info = sort_infos.entry(source).or_default();
            info.children.push(destination);
        }
        for &vertex in in_unique_vertices {
            let (visited, permanent) = sort_infos
                .get(&vertex)
                .map(|info| {
                    (
                        info.temporary_mark || info.permanent_mark,
                        info.permanent_mark,
                    )
                })
                .unwrap_or((false, false));
            if !visited
                && !permanent
                && !depth_first_topological_sort_visit(vertex, &mut sort_infos, out_vertex_order)
            {
                return false;
            }
        }
        out_vertex_order.reverse();
        true
    }

    /// Sort vertices topologically using Kahn's algorithm.
    pub fn kahn_topological_sort(
        in_unique_vertices: &[i32],
        in_unique_edges: &[FDirectedEdge],
        out_vertex_order: &mut Vec<i32>,
    ) -> bool {
        let mut dependencies: Vec<FDirectedEdge> = Vec::new();
        for &(source, destination) in in_unique_edges {
            let dependency = (destination, source);
            if !dependencies.contains(&dependency) {
                dependencies.push(dependency);
            }
        }
        let mut unique_vertices = in_unique_vertices.to_vec();
        while !unique_vertices.is_empty() {
            let independent_vertices: Vec<i32> = unique_vertices
                .iter()
                .copied()
                .filter(|vertex| {
                    !dependencies
                        .iter()
                        .any(|(dependency, _)| dependency == vertex)
                })
                .collect();
            if independent_vertices.is_empty() {
                return false;
            }
            dependencies.retain(|(_, source)| !independent_vertices.contains(source));
            for vertex in &independent_vertices {
                if let Some(index) = unique_vertices
                    .iter()
                    .position(|candidate| candidate == vertex)
                {
                    unique_vertices.swap_remove(index);
                }
            }
            out_vertex_order.extend(independent_vertices);
        }
        true
    }

    /// Find strongly connected components with Tarjan's algorithm.
    pub fn tarjan_strongly_connected_components(
        in_edges: &BTreeSet<FDirectedEdge>,
        out_components: &mut Vec<FStronglyConnectedComponent>,
        b_exclude_single_vertex: bool,
    ) -> bool {
        let mut vertex_infos: BTreeMap<i32, FTarjanVertexInfo> = BTreeMap::new();
        for &(source, destination) in in_edges {
            let info = vertex_infos.entry(source).or_default();
            if !info.children.contains(&destination) {
                info.children.push(destination);
            }
            vertex_infos.entry(destination).or_default();
        }
        let original_len = out_components.len();
        let vertices: Vec<i32> = vertex_infos.keys().copied().collect();
        let mut current_tag = 0;
        let mut vertex_stack = Vec::new();
        for vertex in vertices {
            let is_unvisited = vertex_infos
                .get(&vertex)
                .map(|info| info.tag == -1)
                .unwrap_or(false);
            if is_unvisited {
                tarjan_update(
                    vertex,
                    &mut current_tag,
                    &mut vertex_infos,
                    &mut vertex_stack,
                    out_components,
                    b_exclude_single_vertex,
                );
            }
        }
        out_components.len() > original_len
    }
}

struct FTarjanVertexInfo {
    tag: i32,
    low_link_tag: i32,
    is_on_stack: bool,
    children: Vec<i32>,
}

impl Default for FTarjanVertexInfo {
    /// Create an untagged vertex entry.
    fn default() -> Self {
        Self {
            tag: -1,
            low_link_tag: -1,
            is_on_stack: false,
            children: Vec::new(),
        }
    }
}

/// Visit one vertex of the depth-first topological sort.
fn depth_first_topological_sort_visit(
    in_vertex: i32,
    in_sort_infos: &mut BTreeMap<i32, FDepthFirstSortInfo>,
    out_reverse_order: &mut Vec<i32>,
) -> bool {
    let (permanent, temporary, children) = {
        let info = in_sort_infos.entry(in_vertex).or_default();
        if info.permanent_mark {
            return true;
        }
        if info.temporary_mark {
            return false;
        }
        info.temporary_mark = true;
        (
            info.permanent_mark,
            info.temporary_mark,
            info.children.clone(),
        )
    };
    if permanent || !temporary {
        return true;
    }
    for child in children {
        if !depth_first_topological_sort_visit(child, in_sort_infos, out_reverse_order) {
            return false;
        }
    }
    if let Some(info) = in_sort_infos.get_mut(&in_vertex) {
        info.temporary_mark = false;
        info.permanent_mark = true;
    }
    out_reverse_order.push(in_vertex);
    true
}

/// Recursive Tarjan update for one vertex.
fn tarjan_update(
    in_vertex: i32,
    current_tag: &mut i32,
    vertex_infos: &mut BTreeMap<i32, FTarjanVertexInfo>,
    vertex_stack: &mut Vec<i32>,
    out_components: &mut Vec<FStronglyConnectedComponent>,
    b_exclude_single_vertex: bool,
) {
    let children = {
        let info = vertex_infos.entry(in_vertex).or_default();
        info.tag = *current_tag;
        info.low_link_tag = *current_tag;
        info.is_on_stack = true;
        info.children.clone()
    };
    vertex_stack.push(in_vertex);
    *current_tag += 1;
    for child_vertex in children {
        let child_tag = vertex_infos
            .get(&child_vertex)
            .map(|info| info.tag)
            .unwrap_or(-1);
        if child_tag == -1 {
            tarjan_update(
                child_vertex,
                current_tag,
                vertex_infos,
                vertex_stack,
                out_components,
                b_exclude_single_vertex,
            );
            let child_low = vertex_infos
                .get(&child_vertex)
                .map(|info| info.low_link_tag)
                .unwrap_or(0);
            if let Some(info) = vertex_infos.get_mut(&in_vertex) {
                info.low_link_tag = info.low_link_tag.min(child_low);
            }
        } else {
            let (on_stack, tag) = vertex_infos
                .get(&child_vertex)
                .map(|info| (info.is_on_stack, info.tag))
                .unwrap_or((false, 0));
            if on_stack && let Some(info) = vertex_infos.get_mut(&in_vertex) {
                info.low_link_tag = info.low_link_tag.min(tag);
            }
        }
    }
    let (low_link, tag) = vertex_infos
        .get(&in_vertex)
        .map(|info| (info.low_link_tag, info.tag))
        .unwrap_or((0, 0));
    if low_link == tag {
        let is_single_vertex = vertex_stack.last().copied() == Some(in_vertex);
        if is_single_vertex && b_exclude_single_vertex {
            if let Some(top_vertex) = vertex_stack.pop()
                && let Some(info) = vertex_infos.get_mut(&top_vertex)
            {
                info.is_on_stack = false;
            }
        } else {
            let mut component = FStronglyConnectedComponent::default();
            while let Some(top_vertex) = vertex_stack.pop() {
                if let Some(info) = vertex_infos.get_mut(&top_vertex) {
                    info.is_on_stack = false;
                }
                component.vertices.push(top_vertex);
                if top_vertex == in_vertex {
                    break;
                }
            }
            for &component_vertex in &component.vertices {
                let children = vertex_infos
                    .get(&component_vertex)
                    .map(|info| info.children.clone())
                    .unwrap_or_default();
                for child_vertex in children {
                    if component.vertices.contains(&child_vertex) {
                        component.edges.push((component_vertex, child_vertex));
                    }
                }
            }
            out_components.push(component);
        }
    }
}
