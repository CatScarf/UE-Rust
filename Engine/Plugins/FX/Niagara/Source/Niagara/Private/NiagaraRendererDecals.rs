use crate::dataset::FNiagaraDataSet;
use crate::niagara_decal_renderer_properties::{
    ENiagaraDecalSourceMode, UNiagaraDecalRendererProperties,
};

/// Capacity granularity of decal primitives matching UE `CapacityAlignment = 64`.
pub const DECAL_CAPACITY_ALIGNMENT: i32 = 64;

/// Default shrink hysteresis delay matching UE `GShrinkDelayUpdates = 120`.
pub const DEFAULT_SHRINK_DELAY_UPDATES: i32 = 120;

/// Default cap on distinct per-particle sort-order primitives (`GMaxSortOrderPrimitives = 16`).
pub const DEFAULT_MAX_SORT_ORDER_PRIMITIVES: i32 = 16;

/// Contiguous run of sorted decals sharing one decal primitive (`FSortOrderRange`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FSortOrderRange {
    pub sort_order: i32,
    pub offset: i32,
    pub count: i32,
}

/// Shared primitive settings; any change forces primitive re-addition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FDecalPrimitiveSettings {
    pub material_path: String,
    pub sort_order: i32,
    pub b_draw_in_game: bool,
    pub b_draw_in_editor: bool,
    pub b_cpu_built_instances: bool,
}

/// Axis-aligned world bounding box for decal primitives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FDecalWorldBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub is_valid: bool,
}

impl Default for FDecalWorldBounds {
    /// Construct an empty invalid world bounding box.
    fn default() -> Self {
        Self {
            min: [0.0; 3],
            max: [0.0; 3],
            is_valid: false,
        }
    }
}

impl FDecalWorldBounds {
    /// Build an AABB centered at `center` with half-extents `extent`.
    pub fn build_aabb(center: [f64; 3], extent: [f64; 3]) -> Self {
        Self {
            min: [
                center[0] - extent[0],
                center[1] - extent[1],
                center[2] - extent[2],
            ],
            max: [
                center[0] + extent[0],
                center[1] + extent[1],
                center[2] + extent[2],
            ],
            is_valid: true,
        }
    }

    /// Merge another bounding box into `self`.
    pub fn union(&mut self, other: Self) {
        if !other.is_valid {
            return;
        }
        if !self.is_valid {
            *self = other;
            return;
        }
        for i in 0..3 {
            self.min[i] = self.min[i].min(other.min[i]);
            self.max[i] = self.max[i].max(other.max[i]);
        }
    }

    /// Return box center.
    pub fn center(&self) -> [f64; 3] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        ]
    }

    /// Return half-extents of the bounding box.
    pub fn extent(&self) -> [f64; 3] {
        [
            0.5 * (self.max[0] - self.min[0]),
            0.5 * (self.max[1] - self.min[1]),
            0.5 * (self.max[2] - self.min[2]),
        ]
    }

    /// Return volume of the bounding box.
    pub fn volume(&self) -> f64 {
        if !self.is_valid {
            return 0.0;
        }
        ((self.max[0] - self.min[0]).max(0.0))
            * ((self.max[1] - self.min[1]).max(0.0))
            * ((self.max[2] - self.min[2]).max(0.0))
    }

    /// Expand bounds with 25% slack + 1.0 unit matching UE `FDecalPrimitive::SetBounds`.
    pub fn expand_with_slack(&self) -> Self {
        let ext = self.extent();
        let slack = [
            ext[0] * 0.25 + 1.0,
            ext[1] * 0.25 + 1.0,
            ext[2] * 0.25 + 1.0,
        ];
        Self {
            min: [
                self.min[0] - slack[0],
                self.min[1] - slack[1],
                self.min[2] - slack[2],
            ],
            max: [
                self.max[0] + slack[0],
                self.max[1] + slack[1],
                self.max[2] + slack[2],
            ],
            is_valid: self.is_valid,
        }
    }

    /// Return whether `other` lies completely inside or on the boundary of `self`.
    pub fn is_inside_or_on(&self, other: Self) -> bool {
        self.is_valid
            && other.is_valid
            && other.min[0] >= self.min[0]
            && other.min[1] >= self.min[1]
            && other.min[2] >= self.min[2]
            && other.max[0] <= self.max[0]
            && other.max[1] <= self.max[1]
            && other.max[2] <= self.max[2]
    }
}

/// CPU-built decal instance payload matching UE `FDecalInstance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraDecalInstance {
    pub local_origin: [f32; 3],
    pub rotation: [f32; 4],
    pub half_size: [f32; 3],
    pub color: [f32; 4],
    pub fade: f32,
    pub fade_screen_size: f32,
}

/// Active decal primitive owned by `FNiagaraRendererDecals`.
#[derive(Clone, Debug)]
pub struct FDecalPrimitive {
    pub settings: FDecalPrimitiveSettings,
    pub capacity: i32,
    pub primitive_origin: [f64; 3],
    pub current_world_bounds: FDecalWorldBounds,
    pub cpu_instances: Vec<FNiagaraDecalInstance>,
    pub active_count: i32,
    pub num_updates_below_capacity: i32,
    pub num_empty_updates: i32,
    pub bounds_update_count: u32,
}

impl FDecalPrimitive {
    /// Create a new decal primitive anchored at `world_bounds.center()`.
    pub fn new(
        settings: FDecalPrimitiveSettings,
        capacity: i32,
        world_bounds: FDecalWorldBounds,
        mut cpu_instances: Vec<FNiagaraDecalInstance>,
        instance_origin: [f64; 3],
        active_count: i32,
    ) -> Self {
        let primitive_origin = world_bounds.center();
        if settings.b_cpu_built_instances {
            rebase_cpu_instances(&mut cpu_instances, instance_origin, primitive_origin);
        }
        Self {
            settings,
            capacity,
            primitive_origin,
            current_world_bounds: world_bounds.expand_with_slack(),
            cpu_instances,
            active_count,
            num_updates_below_capacity: 0,
            num_empty_updates: 0,
            bounds_update_count: 0,
        }
    }

    /// Update bounds with slack when decals leave or shrink below 1/64 volume.
    pub fn update_bounds(&mut self, world_bounds: FDecalWorldBounds) {
        let outside = !self.current_world_bounds.is_inside_or_on(world_bounds);
        let too_large = self.current_world_bounds.volume() > 64.0 * world_bounds.volume().max(1.0);
        if !outside && !too_large {
            return;
        }
        self.current_world_bounds = world_bounds.expand_with_slack();
        self.bounds_update_count += 1;
    }
}

/// Align decal primitive capacity with 1.5x growth slack to `DECAL_CAPACITY_ALIGNMENT` (64).
pub fn align_decal_capacity(num_decals: i32) -> i32 {
    let grown = num_decals.max(0) + num_decals.max(0) / 2;
    let aligned = if grown == 0 {
        0
    } else {
        ((grown + DECAL_CAPACITY_ALIGNMENT - 1) / DECAL_CAPACITY_ALIGNMENT)
            * DECAL_CAPACITY_ALIGNMENT
    };
    DECAL_CAPACITY_ALIGNMENT.max(aligned)
}

/// Partition ascending sort orders into at most `max_ranges` runs matching UE `BuildSortOrderRanges`.
pub fn build_sort_order_ranges(sorted_values: &[i32], max_ranges: i32) -> Vec<FSortOrderRange> {
    let mut ranges: Vec<FSortOrderRange> = Vec::new();
    let cap = max_ranges.max(1) as usize;
    for (index, &sort_order) in sorted_values.iter().enumerate() {
        let at_cap = ranges.len() == cap;
        if let Some(last) = ranges.last_mut()
            && (last.sort_order == sort_order || at_cap)
        {
            last.count += 1;
            continue;
        }
        ranges.push(FSortOrderRange {
            sort_order,
            offset: index as i32,
            count: 1,
        });
    }
    ranges
}

/// Rebase CPU decal origins in double precision before converting to float offset.
pub fn rebase_cpu_instances(
    instances: &mut [FNiagaraDecalInstance],
    instance_origin: [f64; 3],
    primitive_origin: [f64; 3],
) {
    let offset = [
        (instance_origin[0] - primitive_origin[0]) as f32,
        (instance_origin[1] - primitive_origin[1]) as f32,
        (instance_origin[2] - primitive_origin[2]) as f32,
    ];
    for inst in instances {
        inst.local_origin[0] += offset[0];
        inst.local_origin[1] += offset[1];
        inst.local_origin[2] += offset[2];
    }
}

/// Niagara Decal Renderer managing sort-order primitives, capacity hysteresis, and CPU extraction.
#[derive(Clone, Debug)]
pub struct FNiagaraRendererDecals {
    pub b_renderer_enabled: bool,
    pub shrink_delay_updates: i32,
    pub max_sort_order_primitives: i32,
    pub decal_primitives: Vec<FDecalPrimitive>,
    pub num_primitive_adds: u64,
}

impl Default for FNiagaraRendererDecals {
    /// Construct a decal renderer with UE 6 CVar defaults.
    fn default() -> Self {
        Self {
            b_renderer_enabled: true,
            shrink_delay_updates: DEFAULT_SHRINK_DELAY_UPDATES,
            max_sort_order_primitives: DEFAULT_MAX_SORT_ORDER_PRIMITIVES,
            decal_primitives: Vec::new(),
            num_primitive_adds: 0,
        }
    }
}

impl FNiagaraRendererDecals {
    /// Return number of active decal primitives.
    pub fn get_num_decal_primitives(&self) -> usize {
        self.decal_primitives.len()
    }

    /// Return summed instance capacity across all active decal primitives.
    pub fn get_decal_primitive_capacity(&self) -> i32 {
        self.decal_primitives.iter().map(|p| p.capacity).sum()
    }

    /// Release all decal primitives immediately.
    pub fn release_all_decals(&mut self) {
        self.decal_primitives.clear();
    }

    /// Gather visible decals from `dataset`, split by sort order, and reconcile primitive pool.
    pub fn update_from_dataset(
        &mut self,
        props: &UNiagaraDecalRendererProperties,
        dataset: &FNiagaraDataSet,
        b_cpu_built_instances: bool,
        sim_to_world_origin: [f64; 3],
    ) {
        if !self.b_renderer_enabled || !props.b_is_enabled {
            self.release_all_decals();
            return;
        }
        let Some(buffer) = dataset.get_current_data() else {
            self.release_all_decals();
            return;
        };

        let mut base_settings = FDecalPrimitiveSettings {
            material_path: props.material_path.clone(),
            sort_order: UNiagaraDecalRendererProperties::default_decal_sort_order(),
            b_draw_in_game: true,
            b_draw_in_editor: true,
            b_cpu_built_instances,
        };

        let mut groups: Vec<(
            FSortOrderRange,
            FDecalWorldBounds,
            Vec<FNiagaraDecalInstance>,
            [f64; 3],
        )> = Vec::new();
        let mut b_split_by_sort_order = false;

        if props.source_mode == ENiagaraDecalSourceMode::Particles {
            let pos_r = props.position_accessor.get_reader(Some(buffer));
            let rot_r = props.orientation_accessor.get_reader(Some(buffer));
            let size_r = props.size_accessor.get_reader(Some(buffer));
            let color_r = props.color_accessor.get_reader(Some(buffer));
            let fade_r = props.fade_accessor.get_reader(Some(buffer));
            let vis_r = props.visible_accessor.get_reader(Some(buffer));
            let tag_r = props.visibility_tag_accessor.get_reader(Some(buffer));
            let sort_r = props.sort_order_accessor.get_reader(Some(buffer));

            let num_particles = buffer.get_num_instances() as usize;
            let mut visible: Vec<usize> = Vec::with_capacity(num_particles);
            for i in 0..num_particles {
                let is_vis = vis_r.get_safe(i, 1) != 0;
                let tag = tag_r.get_safe(i, props.renderer_visibility);
                if is_vis && tag == props.renderer_visibility {
                    visible.push(i);
                }
            }

            let ranges = if sort_r.is_valid() && props.b_sort_order_per_particle {
                b_split_by_sort_order = true;
                visible.sort_by_key(|&idx| sort_r.get_safe(idx, 0));
                let sort_orders: Vec<i32> =
                    visible.iter().map(|&idx| sort_r.get_safe(idx, 0)).collect();
                build_sort_order_ranges(&sort_orders, self.max_sort_order_primitives)
            } else {
                vec![FSortOrderRange {
                    sort_order: 0,
                    offset: 0,
                    count: visible.len() as i32,
                }]
            };

            let def_rot = UNiagaraDecalRendererProperties::default_orientation();
            let def_size = UNiagaraDecalRendererProperties::default_decal_size();
            let def_fade = UNiagaraDecalRendererProperties::default_decal_fade();

            for range in ranges {
                let mut bounds = FDecalWorldBounds::default();
                let mut instances = Vec::new();
                let mut origin = [0.0f64; 3];
                let start = range.offset as usize;
                let end = start + range.count as usize;
                for &pidx in &visible[start..end] {
                    let p = pos_r.get_safe(pidx, [0.0, 0.0, 0.0]);
                    let world_pos = [
                        sim_to_world_origin[0] + f64::from(p[0]),
                        sim_to_world_origin[1] + f64::from(p[1]),
                        sim_to_world_origin[2] + f64::from(p[2]),
                    ];
                    let sz = size_r.get_safe(pidx, def_size);
                    let half = [sz[0].abs() * 0.5, sz[1].abs() * 0.5, sz[2].abs() * 0.5];
                    let radius = f64::from(
                        (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt(),
                    );
                    bounds.union(FDecalWorldBounds::build_aabb(world_pos, [radius; 3]));
                    if b_cpu_built_instances {
                        if instances.is_empty() {
                            origin = world_pos;
                        }
                        instances.push(FNiagaraDecalInstance {
                            local_origin: [
                                (world_pos[0] - origin[0]) as f32,
                                (world_pos[1] - origin[1]) as f32,
                                (world_pos[2] - origin[2]) as f32,
                            ],
                            rotation: rot_r.get_safe(pidx, def_rot),
                            half_size: half,
                            color: color_r.get_safe(pidx, [1.0, 1.0, 1.0, 1.0]),
                            fade: fade_r.get_safe(pidx, def_fade).clamp(0.0, 1.0),
                            fade_screen_size: props.decal_screen_size_fade,
                        });
                    }
                }
                groups.push((range, bounds, instances, origin));
            }
        } else {
            let def_size = UNiagaraDecalRendererProperties::default_decal_size();
            let half = [def_size[0] * 0.5, def_size[1] * 0.5, def_size[2] * 0.5];
            let radius =
                f64::from((half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt());
            let bounds = FDecalWorldBounds::build_aabb(sim_to_world_origin, [radius; 3]);
            let instances = if b_cpu_built_instances {
                vec![FNiagaraDecalInstance {
                    local_origin: [0.0; 3],
                    rotation: UNiagaraDecalRendererProperties::default_orientation(),
                    half_size: half,
                    color: [1.0; 4],
                    fade: UNiagaraDecalRendererProperties::default_decal_fade(),
                    fade_screen_size: props.decal_screen_size_fade,
                }]
            } else {
                Vec::new()
            };
            groups.push((
                FSortOrderRange {
                    sort_order: 0,
                    offset: 0,
                    count: 1,
                },
                bounds,
                instances,
                sim_to_world_origin,
            ));
        }

        let mut previous = std::mem::take(&mut self.decal_primitives);
        for (range, mut bounds, mut instances, origin) in groups {
            let num_decals = range.count;
            base_settings.sort_order = range.sort_order;
            let mut prim = previous
                .iter()
                .position(|p| p.settings.sort_order == base_settings.sort_order)
                .map(|idx| previous.swap_remove(idx));

            let mut b_re_add = prim.as_ref().is_none_or(|p| p.settings != base_settings);
            let mut capacity = prim.as_ref().map_or(0, |p| p.capacity);
            if b_cpu_built_instances {
                b_re_add |= capacity != num_decals;
                capacity = num_decals;
            } else if !b_re_add {
                if num_decals > capacity {
                    b_re_add = true;
                } else if capacity > 4 * DECAL_CAPACITY_ALIGNMENT && num_decals * 4 < capacity {
                    if let Some(p) = prim.as_mut() {
                        p.num_updates_below_capacity += 1;
                        b_re_add = p.num_updates_below_capacity > self.shrink_delay_updates;
                    }
                } else if let Some(p) = prim.as_mut() {
                    p.num_updates_below_capacity = 0;
                }
            }
            if b_re_add && !b_cpu_built_instances {
                capacity = align_decal_capacity(num_decals);
            }
            if num_decals == 0 && (b_re_add || b_cpu_built_instances) {
                continue;
            }
            if !bounds.is_valid {
                bounds = FDecalWorldBounds::build_aabb(sim_to_world_origin, [1.0; 3]);
            }
            let final_prim = if b_re_add {
                self.num_primitive_adds += 1;
                FDecalPrimitive::new(
                    base_settings.clone(),
                    capacity,
                    bounds,
                    instances,
                    origin,
                    num_decals,
                )
            } else if let Some(mut p) = prim {
                p.update_bounds(bounds);
                p.active_count = num_decals;
                p.num_empty_updates = 0;
                if b_cpu_built_instances {
                    rebase_cpu_instances(&mut instances, origin, p.primitive_origin);
                    p.cpu_instances = instances;
                }
                p
            } else {
                continue;
            };
            self.decal_primitives.push(final_prim);
        }

        // Retain recently-emptied per-particle sort-order primitives until shrink delay expires
        for mut p in previous {
            base_settings.sort_order = p.settings.sort_order;
            let keep =
                b_split_by_sort_order && !b_cpu_built_instances && p.settings == base_settings;
            if keep {
                p.num_empty_updates += 1;
                if p.num_empty_updates <= self.shrink_delay_updates {
                    p.active_count = 0;
                    self.decal_primitives.push(p);
                }
            }
        }
    }
}
