use crate::nav_areas_nav_area::UNavArea;
use crate::nav_filters_navigation_query_filter::FNavigationQueryFilter;
use crate::navigation_system_types::{ERuntimeGenerationType, FNavAgentProperties, FNavBox};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use ue_core::transform::FVector;

/// Pathfinding execution mode matching UE 6 EPathFindingMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EPathFindingMode {
    #[default]
    Regular = 0,
    Hierarchical = 1,
}

/// Supported area registration entry matching UE 6 FSupportedAreaData.
#[derive(Debug, Clone, PartialEq)]
pub struct FSupportedAreaData {
    pub area_class_name: String,
    pub area_id: u8,
    pub area: UNavArea,
}

/// Global counter generating unique asynchronous pathfinding query IDs.
static NEXT_ASYNC_QUERY_ID: AtomicU32 = AtomicU32::new(1);

/// Query descriptor for synchronous or asynchronous pathfinding matching UE 6 FPathFindingQueryData.
#[derive(Debug, Clone, PartialEq)]
pub struct FPathFindingQueryData {
    pub owner_id: u64,
    pub start_location: FVector,
    pub end_location: FVector,
    pub query_filter: FNavigationQueryFilter,
    pub nav_data_flags: u32,
    pub allow_partial_paths: bool,
    pub require_navigable_end_location: bool,
    pub cost_limit: f64,
}

impl Default for FPathFindingQueryData {
    /// Construct a default pathfinding query allowing partial paths with unbounded cost.
    fn default() -> Self {
        Self {
            owner_id: 0,
            start_location: [0.0; 3],
            end_location: [0.0; 3],
            query_filter: FNavigationQueryFilter::default(),
            nav_data_flags: 0,
            allow_partial_paths: true,
            require_navigable_end_location: true,
            cost_limit: f64::MAX,
        }
    }
}

impl FPathFindingQueryData {
    /// Compute a clamped heuristic-scaled cost limit matching UE 6 FPathFindingQuery::ComputeCostLimitFromHeuristic.
    pub fn compute_cost_limit_from_heuristic(
        start: FVector,
        end: FVector,
        heuristic_scale: f64,
        cost_limit_factor: f64,
        minimum_cost_limit: f64,
    ) -> f64 {
        if cost_limit_factor >= f64::from(f32::MAX) {
            return f64::from(f32::MAX);
        }
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let dz = end[2] - start[2];
        let estimate = heuristic_scale * (dx * dx + dy * dy + dz * dz).sqrt();
        (cost_limit_factor * estimate).clamp(minimum_cost_limit, f64::MAX)
    }
}

/// Queued asynchronous pathfinding request matching UE 6 FAsyncPathFindingQuery.
#[derive(Debug, Clone, PartialEq)]
pub struct FAsyncPathFindingQuery {
    pub query_id: u32,
    pub data: FPathFindingQueryData,
    pub mode: EPathFindingMode,
}

impl FAsyncPathFindingQuery {
    /// Allocate a new asynchronous pathfinding query with a unique non-zero ID.
    pub fn new(data: FPathFindingQueryData, mode: EPathFindingMode) -> Self {
        Self {
            query_id: NEXT_ASYNC_QUERY_ID.fetch_add(1, Ordering::Relaxed),
            data,
            mode,
        }
    }
}

/// Base navigation data actor managing area registration, query filter cache, and suspended dirty regions matching UE 6 ANavigationData.
#[derive(Debug, Clone)]
pub struct ANavigationData {
    pub nav_data_config: FNavAgentProperties,
    pub runtime_generation: ERuntimeGenerationType,
    pub enable_drawing: bool,
    pub force_rebuild_on_load: bool,
    pub auto_destroy_when_no_navigation: bool,
    pub can_be_main_nav_data: bool,
    pub can_spawn_on_rebuild: bool,
    pub rebuild_suspended: bool,
    pub max_dirty_areas_while_suspended: usize,
    pub supported_areas: Vec<FSupportedAreaData>,
    pub default_query_filter: FNavigationQueryFilter,
    pub query_filter_cache: BTreeMap<String, FNavigationQueryFilter>,
    pub suspended_dirty_areas: Vec<FNavBox>,
}

impl Default for ANavigationData {
    /// Construct base ANavigationData with UE 6 defaults and max suspended dirty limit `32768`.
    fn default() -> Self {
        Self {
            nav_data_config: FNavAgentProperties::default(),
            runtime_generation: ERuntimeGenerationType::Static,
            enable_drawing: false,
            force_rebuild_on_load: false,
            auto_destroy_when_no_navigation: true,
            can_be_main_nav_data: true,
            can_spawn_on_rebuild: true,
            rebuild_suspended: false,
            max_dirty_areas_while_suspended: 32_768,
            supported_areas: Vec::new(),
            default_query_filter: FNavigationQueryFilter::default(),
            query_filter_cache: BTreeMap::new(),
            suspended_dirty_areas: Vec::new(),
        }
    }
}

impl ANavigationData {
    /// Register a navigation area if absent and return its assigned area ID (`0..64`).
    pub fn register_area(&mut self, area: UNavArea) -> Option<u8> {
        if let Some(existing) = self
            .supported_areas
            .iter()
            .find(|a| a.area_class_name == area.class_name)
        {
            return Some(existing.area_id);
        }
        if self.supported_areas.len() >= 64 {
            return None;
        }
        let area_id = self.supported_areas.len() as u8;
        self.default_query_filter
            .set_area_cost(area_id, area.default_cost);
        self.default_query_filter
            .set_fixed_area_entering_cost(area_id, area.fixed_area_entering_cost);
        if !area.is_walkable() {
            self.default_query_filter.set_excluded_area(area_id);
        }
        self.supported_areas.push(FSupportedAreaData {
            area_class_name: area.class_name.clone(),
            area_id,
            area,
        });
        Some(area_id)
    }

    /// Look up the assigned area ID for `area_class_name`.
    pub fn get_area_id(&self, area_class_name: &str) -> Option<u8> {
        self.supported_areas
            .iter()
            .find(|a| a.area_class_name == area_class_name)
            .map(|a| a.area_id)
    }

    /// Store a compiled query filter in the cache under `filter_key`.
    pub fn store_query_filter(
        &mut self,
        filter_key: impl Into<String>,
        filter: FNavigationQueryFilter,
    ) {
        self.query_filter_cache.insert(filter_key.into(), filter);
    }

    /// Fetch a cached query filter by `filter_key`.
    pub fn get_query_filter(&self, filter_key: &str) -> Option<&FNavigationQueryFilter> {
        self.query_filter_cache.get(filter_key)
    }

    /// Queue a dirty bounding box while generation is suspended, respecting `max_dirty_areas_while_suspended`.
    pub fn queue_suspended_dirty_area(&mut self, bounds: FNavBox) -> bool {
        if self.suspended_dirty_areas.len() >= self.max_dirty_areas_while_suspended {
            return false;
        }
        self.suspended_dirty_areas.push(bounds);
        true
    }
}
