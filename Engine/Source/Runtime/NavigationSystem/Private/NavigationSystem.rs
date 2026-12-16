#[path = "AbstractNavData.rs"]
pub mod abstract_nav_data;
#[path = "BaseGeneratedNavLinksProxy.rs"]
pub mod base_generated_nav_links_proxy;
#[path = "../../AIModule/Public/GraphAStar.rs"]
mod graph;
#[path = "NavAreas/NavArea.rs"]
pub mod nav_areas_nav_area;
#[path = "NavAreas/NavArea_Default.rs"]
pub mod nav_areas_nav_area_default;
#[path = "NavAreas/NavArea_LowHeight.rs"]
pub mod nav_areas_nav_area_low_height;
#[path = "NavAreas/NavAreaMeta.rs"]
pub mod nav_areas_nav_area_meta;
#[path = "NavAreas/NavAreaMeta_SwitchByAgent.rs"]
pub mod nav_areas_nav_area_meta_switch_by_agent;
#[path = "NavAreas/NavArea_Null.rs"]
pub mod nav_areas_nav_area_null;
#[path = "NavAreas/NavArea_Obstacle.rs"]
pub mod nav_areas_nav_area_obstacle;
#[path = "NavCollision.rs"]
pub mod nav_collision;
#[path = "NavFilters/NavigationQueryFilter.rs"]
pub mod nav_filters_navigation_query_filter;
#[path = "NavFilters/RecastFilter_UseDefaultArea.rs"]
pub mod nav_filters_recast_filter_use_default_area;
#[path = "NavGraph/NavGraphGenerator.rs"]
pub mod nav_graph_nav_graph_generator;
#[path = "NavGraph/NavigationGraph.rs"]
pub mod nav_graph_navigation_graph;
#[path = "NavLinkComponent.rs"]
pub mod nav_link_component;
#[path = "NavLinkCustomComponent.rs"]
pub mod nav_link_custom_component;
#[path = "NavLinkRenderingComponent.rs"]
pub mod nav_link_rendering_component;
#[path = "NavMesh/LinkGenerationConfig.rs"]
pub mod nav_mesh_link_generation_config;
#[path = "NavMesh/NavMeshBoundsVolume.rs"]
pub mod nav_mesh_nav_mesh_bounds_volume;
#[path = "NavMesh/NavMeshHoverInspector.rs"]
pub mod nav_mesh_nav_mesh_hover_inspector;
#[path = "NavMesh/NavMeshPath.rs"]
pub mod nav_mesh_nav_mesh_path;
#[path = "NavMesh/NavMeshRenderingComponent.rs"]
pub mod nav_mesh_nav_mesh_rendering_component;
#[path = "NavMesh/NavMeshTileSignificance.rs"]
pub mod nav_mesh_nav_mesh_tile_significance;
#[path = "NavMesh/NavTestRenderingComponent.rs"]
pub mod nav_mesh_nav_test_rendering_component;
#[path = "NavMesh/NavigationBakingVolume.rs"]
pub mod nav_mesh_navigation_baking_volume;
#[path = "NavMesh/PImplRecastNavMesh.rs"]
pub mod nav_mesh_p_impl_recast_nav_mesh;
#[path = "NavMesh/RecastHelpers.rs"]
pub mod nav_mesh_recast_helpers;
#[path = "../Public/NavMesh/RecastInternalDebugData.rs"]
pub mod nav_mesh_recast_internal_debug_data;
#[path = "NavMesh/RecastNavMesh.rs"]
pub mod nav_mesh_recast_nav_mesh;
#[path = "NavMesh/RecastNavMeshDataChunk.rs"]
pub mod nav_mesh_recast_nav_mesh_data_chunk;
#[path = "NavMesh/RecastNavMeshGenerator.rs"]
pub mod nav_mesh_recast_nav_mesh_generator;
#[path = "NavMesh/RecastNonTransactionalNavQuery.rs"]
pub mod nav_mesh_recast_non_transactional_nav_query;
#[path = "NavModifierComponent.rs"]
pub mod nav_modifier_component;
#[path = "NavModifierVolume.rs"]
pub mod nav_modifier_volume;
#[path = "NavRelevantComponent.rs"]
pub mod nav_relevant_component;
#[path = "NavSystemConfigOverride.rs"]
pub mod nav_system_config_override;
#[path = "NavigationData.rs"]
pub mod navigation_data;
#[path = "NavigationDataHandler.rs"]
pub mod navigation_data_handler;
#[path = "NavigationDebugObserver.rs"]
pub mod navigation_debug_observer;
#[path = "NavigationDirtyAreasController.rs"]
pub mod navigation_dirty_areas_controller;
#[path = "NavigationInterfaces.rs"]
pub mod navigation_interfaces;
#[path = "NavigationInvokerComponent.rs"]
pub mod navigation_invoker_component;
#[path = "NavigationObjectRepository.rs"]
pub mod navigation_object_repository;
#[path = "NavigationOctree.rs"]
pub mod navigation_octree;
#[path = "NavigationOctreeController.rs"]
pub mod navigation_octree_controller;
#[path = "NavigationPath.rs"]
pub mod navigation_path;
#[path = "NavigationPathfindingObserver.rs"]
pub mod navigation_pathfinding_observer;
#[path = "NavigationSystemEditorInterface.rs"]
pub mod navigation_system_editor_interface;
#[path = "NavigationSystemModule.rs"]
pub mod navigation_system_module;
#[path = "NavigationSystemTypes.rs"]
pub mod navigation_system_types;
#[path = "NavigationTestingActor.rs"]
pub mod navigation_testing_actor;
#[path = "SplineNavModifierComponent.rs"]
pub mod spline_nav_modifier_component;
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
