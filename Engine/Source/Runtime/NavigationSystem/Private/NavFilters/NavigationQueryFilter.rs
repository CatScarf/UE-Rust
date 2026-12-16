/// Per-area cost and exclusion override matching UE 6 FNavigationFilterArea.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavigationFilterArea {
    pub area_class_name: String,
    pub travel_cost_override: f32,
    pub entering_cost_override: f32,
    pub is_excluded: bool,
    pub override_travel_cost: bool,
    pub override_entering_cost: bool,
}

/// Bitmask of polygon filter flags matching UE 6 FNavigationFilterFlags.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FNavigationFilterFlags {
    pub packed: u16,
}

/// Runtime evaluated navigation query filter (64 area cost table + include/exclude masks) matching UE 6 FNavigationQueryFilter.
#[derive(Debug, Clone, PartialEq)]
pub struct FNavigationQueryFilter {
    pub area_costs: [f32; 64],
    pub fixed_area_entering_costs: [f32; 64],
    pub excluded_areas_mask: u64,
    pub include_flags: u16,
    pub exclude_flags: u16,
    pub max_search_nodes: u32,
    pub backtrack_enabled: bool,
}

impl Default for FNavigationQueryFilter {
    /// Construct a default query filter with unit area costs and all flags included.
    fn default() -> Self {
        Self {
            area_costs: [1.0; 64],
            fixed_area_entering_costs: [0.0; 64],
            excluded_areas_mask: 0,
            include_flags: 0xFFFF,
            exclude_flags: 0,
            max_search_nodes: 2048,
            backtrack_enabled: false,
        }
    }
}

impl FNavigationQueryFilter {
    /// Override travel cost multiplier for `area_id` (`0..64`).
    pub fn set_area_cost(&mut self, area_id: u8, cost: f32) {
        if (area_id as usize) < 64 {
            self.area_costs[area_id as usize] = cost.max(1.0);
        }
    }

    /// Override fixed entering cost for `area_id` (`0..64`).
    pub fn set_fixed_area_entering_cost(&mut self, area_id: u8, cost: f32) {
        if (area_id as usize) < 64 {
            self.fixed_area_entering_costs[area_id as usize] = cost.max(0.0);
        }
    }

    /// Exclude `area_id` (`0..64`) from pathfinding traversal.
    pub fn set_excluded_area(&mut self, area_id: u8) {
        if area_id < 64 {
            self.excluded_areas_mask |= 1u64 << area_id;
        }
    }

    /// Return true when a polygon with `(area_id, poly_flags)` passes this filter.
    pub fn pass_filter(&self, area_id: u8, poly_flags: u16) -> bool {
        if area_id >= 64 || (self.excluded_areas_mask & (1u64 << area_id)) != 0 {
            return false;
        }
        (poly_flags & self.include_flags) != 0 && (poly_flags & self.exclude_flags) == 0
    }

    /// Evaluate traversal cost across `distance` through `area_id`.
    pub fn get_traversal_cost(&self, area_id: u8, distance: f32, entering_new_area: bool) -> f32 {
        let idx = (area_id as usize).min(63);
        let base = distance * self.area_costs[idx];
        if entering_new_area {
            base + self.fixed_area_entering_costs[idx]
        } else {
            base
        }
    }
}

/// Asset-level navigation query filter descriptor matching UE 6 UNavigationQueryFilter.
#[derive(Debug, Clone, PartialEq)]
pub struct UNavigationQueryFilter {
    pub areas: Vec<FNavigationFilterArea>,
    pub include_flags: FNavigationFilterFlags,
    pub exclude_flags: FNavigationFilterFlags,
    pub instantiate_for_querier: bool,
    pub is_meta_filter: bool,
}

impl Default for UNavigationQueryFilter {
    /// Construct a default filter including all flags (`0xFFFF`) and excluding none.
    fn default() -> Self {
        Self {
            areas: Vec::new(),
            include_flags: FNavigationFilterFlags { packed: 0xFFFF },
            exclude_flags: FNavigationFilterFlags { packed: 0 },
            instantiate_for_querier: false,
            is_meta_filter: false,
        }
    }
}

impl UNavigationQueryFilter {
    /// Add or update a travel cost override for `area_class_name`.
    pub fn add_travel_cost_override(&mut self, area_class_name: &str, travel_cost: f32) {
        if let Some(entry) = self
            .areas
            .iter_mut()
            .find(|a| a.area_class_name == area_class_name)
        {
            entry.override_travel_cost = true;
            entry.travel_cost_override = travel_cost;
        } else {
            self.areas.push(FNavigationFilterArea {
                area_class_name: area_class_name.to_string(),
                travel_cost_override: travel_cost,
                override_travel_cost: true,
                ..FNavigationFilterArea::default()
            });
        }
    }

    /// Add or update a fixed entering cost override for `area_class_name`.
    pub fn add_entering_cost_override(&mut self, area_class_name: &str, entering_cost: f32) {
        if let Some(entry) = self
            .areas
            .iter_mut()
            .find(|a| a.area_class_name == area_class_name)
        {
            entry.override_entering_cost = true;
            entry.entering_cost_override = entering_cost;
        } else {
            self.areas.push(FNavigationFilterArea {
                area_class_name: area_class_name.to_string(),
                entering_cost_override: entering_cost,
                override_entering_cost: true,
                ..FNavigationFilterArea::default()
            });
        }
    }

    /// Exclude `area_class_name` in this filter definition.
    pub fn add_excluded_area(&mut self, area_class_name: &str) {
        if let Some(entry) = self
            .areas
            .iter_mut()
            .find(|a| a.area_class_name == area_class_name)
        {
            entry.is_excluded = true;
        } else {
            self.areas.push(FNavigationFilterArea {
                area_class_name: area_class_name.to_string(),
                is_excluded: true,
                ..FNavigationFilterArea::default()
            });
        }
    }

    /// Bake this descriptor's overrides and flags into runtime `filter` using `resolve_area_id`.
    pub fn initialize_filter<F>(&self, filter: &mut FNavigationQueryFilter, mut resolve_area_id: F)
    where
        F: FnMut(&str) -> Option<u8>,
    {
        for area in &self.areas {
            let Some(area_id) = resolve_area_id(&area.area_class_name) else {
                continue;
            };
            if area.is_excluded {
                filter.set_excluded_area(area_id);
            } else {
                if area.override_travel_cost {
                    filter.set_area_cost(area_id, area.travel_cost_override.max(1.0));
                }
                if area.override_entering_cost {
                    filter.set_fixed_area_entering_cost(
                        area_id,
                        area.entering_cost_override.max(0.0),
                    );
                }
            }
        }
        filter.include_flags = self.include_flags.packed;
        filter.exclude_flags = self.exclude_flags.packed;
    }
}
