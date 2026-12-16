use crate::navigation_system_types::{FCompositeNavModifier, FNavBox};
use std::collections::BTreeMap;
use ue_core::transform::FVector;

/// Geometry gathering mode for octree elements matching UE 6 ENavDataGatheringMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ENavDataGatheringMode {
    #[default]
    Default = 0,
    Instant = 1,
    Lazy = 2,
}

/// Geometry storage mode matching UE 6 FNavigationOctree::ENavGeometryStoringMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ENavGeometryStoringMode {
    #[default]
    SkipNavGeometry = 0,
    StoreNavGeometry = 1,
}

/// Exported navigation geometry and modifier payload matching UE 6 FNavigationRelevantData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavigationRelevantData {
    pub source_id: u64,
    pub bounds: FNavBox,
    pub modifiers: FCompositeNavModifier,
    pub collision_vertices: Vec<FVector>,
    pub collision_indices: Vec<i32>,
    pub pending_lazy_geometry_gathering: bool,
    pub pending_lazy_modifiers_gathering: bool,
    pub supports_gathering_geometry_slices: bool,
}

impl FNavigationRelevantData {
    /// Return true when this element owns either collision geometry or modifiers.
    pub fn has_data(&self) -> bool {
        !self.collision_vertices.is_empty() || !self.modifiers.is_empty()
    }

    /// Approximate allocated heap memory of exported geometry buffers in bytes.
    pub fn get_geometry_allocated_size(&self) -> usize {
        self.collision_vertices.len() * std::mem::size_of::<FVector>()
            + self.collision_indices.len() * std::mem::size_of::<i32>()
    }
}

/// Spatial octree element matching UE 6 FNavigationOctreeElement.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavigationOctreeElement {
    pub element_id: u64,
    pub bounds: FNavBox,
    pub data: FNavigationRelevantData,
}

/// Spatial index of navigation-relevant world objects matching UE 6 FNavigationOctree.
#[derive(Debug, Clone)]
pub struct FNavigationOctree {
    pub origin: FVector,
    pub radius: f64,
    pub default_gathering_mode: ENavDataGatheringMode,
    pub gather_geometry: bool,
    pub nodes_memory: usize,
    pub elements: Vec<Option<FNavigationOctreeElement>>,
    pub object_to_index: BTreeMap<u64, usize>,
}

impl Default for FNavigationOctree {
    /// Construct a default navigation octree centered at origin with radius `64000.0`.
    fn default() -> Self {
        Self::new([0.0; 3], 64_000.0)
    }
}

impl FNavigationOctree {
    /// Construct a navigation octree with explicit center `origin` and half-extent `radius`.
    pub fn new(origin: FVector, radius: f64) -> Self {
        Self {
            origin,
            radius,
            default_gathering_mode: ENavDataGatheringMode::Instant,
            gather_geometry: false,
            nodes_memory: 0,
            elements: Vec::new(),
            object_to_index: BTreeMap::new(),
        }
    }

    /// Set the default geometry gathering mode.
    pub fn set_data_gathering_mode(&mut self, mode: ENavDataGatheringMode) {
        self.default_gathering_mode = mode;
    }

    /// Enable or disable storing raw navigable collision geometry inside octree elements.
    pub fn set_navigable_geometry_storing_mode(&mut self, mode: ENavGeometryStoringMode) {
        self.gather_geometry = mode == ENavGeometryStoringMode::StoreNavGeometry;
    }

    /// Insert or replace an octree element indexed by `element.element_id`.
    pub fn add_node(&mut self, element: FNavigationOctreeElement) -> usize {
        let id = element.element_id;
        if let Some(&existing) = self.object_to_index.get(&id) {
            if let Some(old) = &self.elements[existing] {
                self.nodes_memory = self
                    .nodes_memory
                    .saturating_sub(old.data.get_geometry_allocated_size());
            }
            self.nodes_memory += element.data.get_geometry_allocated_size();
            self.elements[existing] = Some(element);
            return existing;
        }
        let idx = self.elements.len();
        self.nodes_memory += element.data.get_geometry_allocated_size();
        self.elements.push(Some(element));
        self.object_to_index.insert(id, idx);
        idx
    }

    /// Remove the octree element associated with `element_id` if present.
    pub fn remove_node(&mut self, element_id: u64) -> Option<FNavigationOctreeElement> {
        let idx = self.object_to_index.remove(&element_id)?;
        let removed = self.elements[idx].take()?;
        self.nodes_memory = self
            .nodes_memory
            .saturating_sub(removed.data.get_geometry_allocated_size());
        Some(removed)
    }

    /// Update the bounding box of existing element `element_id`.
    pub fn update_node_bounds(&mut self, element_id: u64, new_bounds: FNavBox) -> bool {
        let Some(&idx) = self.object_to_index.get(&element_id) else {
            return false;
        };
        if let Some(elem) = &mut self.elements[idx] {
            elem.bounds = new_bounds;
            elem.data.bounds = new_bounds;
            return true;
        }
        false
    }

    /// Collect all octree elements whose bounding boxes intersect `query_bounds`.
    pub fn find_elements_with_bounds(
        &self,
        query_bounds: &FNavBox,
    ) -> Vec<&FNavigationOctreeElement> {
        self.elements
            .iter()
            .filter_map(|slot| slot.as_ref())
            .filter(|e| e.bounds.intersects(query_bounds))
            .collect()
    }

    /// Trigger lazy gathering hooks on `data` when pending flags are set.
    pub fn demand_lazy_data_gathering<F>(&self, data: &mut FNavigationRelevantData, mut gather: F)
    where
        F: FnMut(&mut FNavigationRelevantData),
    {
        if data.pending_lazy_geometry_gathering && !data.supports_gathering_geometry_slices {
            gather(data);
            data.pending_lazy_geometry_gathering = false;
        }
        if data.pending_lazy_modifiers_gathering {
            data.pending_lazy_modifiers_gathering = false;
        }
    }
}
