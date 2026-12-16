use hashbrown::HashMap;

use crate::compiled_data::FNiagaraDataSetCompiledData;
use crate::data_set_accessor::{FNiagaraDataSetAccessor, FNiagaraDataSetAccessorInt32};
use crate::dataset::FNiagaraDataSet;

/// Configuration for Niagara's component renderer matching UE `UNiagaraComponentRendererProperties`.
#[derive(Clone, Debug)]
pub struct UNiagaraComponentRendererProperties {
    pub component_type_name: String,
    pub component_count_limit: u32,
    pub b_assign_components_on_particle_id: bool,
    pub b_only_create_components_on_particle_spawn: bool,
    pub b_only_activate_newly_assigned_components: bool,
    pub renderer_visibility: i32,
    pub b_is_enabled: bool,
    pub position_binding: String,
    pub scale_binding: String,
    pub enabled_binding: String,
    pub visibility_tag_binding: String,
    pub unique_id_binding: String,
    pub position_accessor: FNiagaraDataSetAccessor<[f32; 3]>,
    pub scale_accessor: FNiagaraDataSetAccessor<[f32; 3]>,
    pub enabled_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub visibility_tag_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub unique_id_accessor: FNiagaraDataSetAccessorInt32<i32>,
}

impl Default for UNiagaraComponentRendererProperties {
    /// Construct component renderer properties with UE 6 default count limit (15) and bindings.
    fn default() -> Self {
        Self {
            component_type_name: String::new(),
            component_count_limit: 15,
            b_assign_components_on_particle_id: true,
            b_only_create_components_on_particle_spawn: false,
            b_only_activate_newly_assigned_components: true,
            renderer_visibility: 0,
            b_is_enabled: true,
            position_binding: "Position".to_string(),
            scale_binding: "Scale".to_string(),
            enabled_binding: "Enabled".to_string(),
            visibility_tag_binding: "RibbonID".to_string(),
            unique_id_binding: "UniqueID".to_string(),
            position_accessor: FNiagaraDataSetAccessor::default(),
            scale_accessor: FNiagaraDataSetAccessor::default(),
            enabled_accessor: FNiagaraDataSetAccessorInt32::default(),
            visibility_tag_accessor: FNiagaraDataSetAccessorInt32::default(),
            unique_id_accessor: FNiagaraDataSetAccessorInt32::default(),
        }
    }
}

impl UNiagaraComponentRendererProperties {
    /// Bind dataset accessors against `compiled_data`.
    pub fn cache_from_compiled_data(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
    ) {
        self.position_accessor
            .init(compiled_data, &self.position_binding);
        self.scale_accessor.init(compiled_data, &self.scale_binding);
        self.enabled_accessor
            .init(compiled_data, &self.enabled_binding);
        self.visibility_tag_accessor
            .init(compiled_data, &self.visibility_tag_binding);
        self.unique_id_accessor
            .init(compiled_data, &self.unique_id_binding);
    }
}

/// Live pooled component instance driven by `FNiagaraRendererComponents`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraRenderedComponent {
    pub component_id: u64,
    pub assigned_particle_id: Option<i32>,
    pub location: [f32; 3],
    pub scale: [f32; 3],
    pub b_active: bool,
    pub b_visible: bool,
    pub activation_count: u32,
}

/// Niagara component renderer synchronizing scene component pools with particle lifetimes.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraRendererComponents {
    pool: Vec<FNiagaraRenderedComponent>,
    particle_id_to_slot: HashMap<i32, usize>,
    next_component_id: u64,
}

impl FNiagaraRendererComponents {
    /// Construct an empty component renderer.
    pub fn new() -> Self {
        Self {
            pool: Vec::new(),
            particle_id_to_slot: HashMap::new(),
            next_component_id: 1,
        }
    }

    /// Synchronize pooled components with visible particles in `dataset`, enforcing `component_count_limit`.
    pub fn update_from_dataset(
        &mut self,
        props: &UNiagaraComponentRendererProperties,
        dataset: &FNiagaraDataSet,
    ) {
        if !props.b_is_enabled {
            self.reset_all();
            return;
        }
        let Some(buffer) = dataset.get_current_data() else {
            self.reset_all();
            return;
        };

        let pos_r = props.position_accessor.get_reader(Some(buffer));
        let scale_r = props.scale_accessor.get_reader(Some(buffer));
        let enabled_r = props.enabled_accessor.get_reader(Some(buffer));
        let tag_r = props.visibility_tag_accessor.get_reader(Some(buffer));
        let uid_r = props.unique_id_accessor.get_reader(Some(buffer));

        let num_particles = buffer.get_num_instances() as usize;
        let limit = props.component_count_limit as usize;
        let mut touched_slots = vec![false; self.pool.len()];
        let mut active_assigned = 0usize;

        for idx in 0..num_particles {
            if active_assigned >= limit {
                break;
            }
            let enabled = enabled_r.get_safe(idx, 1) != 0;
            let tag = tag_r.get_safe(idx, props.renderer_visibility);
            if !enabled || tag != props.renderer_visibility {
                continue;
            }
            let pid = if props.b_assign_components_on_particle_id && uid_r.is_valid() {
                uid_r.get_safe(idx, idx as i32)
            } else {
                idx as i32
            };
            let loc = pos_r.get_safe(idx, [0.0; 3]);
            let scl = scale_r.get_safe(idx, [1.0; 3]);

            let (slot, newly_assigned) = if let Some(&existing) = self.particle_id_to_slot.get(&pid)
            {
                (existing, false)
            } else if let Some(free_slot) = self
                .pool
                .iter()
                .position(|c| c.assigned_particle_id.is_none())
            {
                self.particle_id_to_slot.insert(pid, free_slot);
                (free_slot, true)
            } else if self.pool.len() < limit {
                let id = self.next_component_id;
                self.next_component_id += 1;
                let slot = self.pool.len();
                self.pool.push(FNiagaraRenderedComponent {
                    component_id: id,
                    assigned_particle_id: Some(pid),
                    location: loc,
                    scale: scl,
                    b_active: false,
                    b_visible: false,
                    activation_count: 0,
                });
                touched_slots.push(true);
                self.particle_id_to_slot.insert(pid, slot);
                (slot, true)
            } else {
                break;
            };

            let comp = &mut self.pool[slot];
            comp.assigned_particle_id = Some(pid);
            comp.location = loc;
            comp.scale = scl;
            comp.b_visible = true;
            if newly_assigned || !props.b_only_activate_newly_assigned_components {
                comp.b_active = true;
                comp.activation_count += 1;
            }
            touched_slots[slot] = true;
            active_assigned += 1;
        }

        // Deactivate and release components whose particles died or became invisible
        for (slot, touched) in touched_slots.iter().enumerate() {
            if !*touched {
                let comp = &mut self.pool[slot];
                if let Some(old_pid) = comp.assigned_particle_id.take() {
                    self.particle_id_to_slot.remove(&old_pid);
                }
                comp.b_active = false;
                comp.b_visible = false;
            }
        }
    }

    /// Deactivate and unassign all pooled components.
    pub fn reset_all(&mut self) {
        self.particle_id_to_slot.clear();
        for comp in &mut self.pool {
            comp.assigned_particle_id = None;
            comp.b_active = false;
            comp.b_visible = false;
        }
    }

    /// Return all pooled components.
    pub fn components(&self) -> &[FNiagaraRenderedComponent] {
        &self.pool
    }

    /// Count currently active assigned components.
    pub fn active_component_count(&self) -> usize {
        self.pool.iter().filter(|c| c.b_active).count()
    }
}
