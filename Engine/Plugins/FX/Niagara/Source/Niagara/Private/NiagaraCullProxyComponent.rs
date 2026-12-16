/// Global CSV stat name for total active cull proxies (`UNiagaraCullProxyComponent::TotalCullProxiesName`).
pub const TOTAL_CULL_PROXIES_STAT_NAME: &str = "TotalCullProxies";

/// Culled component tracking entry matching `FNiagaraCulledComponentInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraCulledComponentInfo {
    pub component_id: u64,
    pub alive: bool,
}

/// Shared proxy component representing culled instances matching `UNiagaraCullProxyComponent`.
#[derive(Clone, Debug)]
pub struct UNiagaraCullProxyComponent {
    pub asset_name: String,
    pub allow_scalability: bool,
    pub paused: bool,
    pub max_system_proxies: usize,
    pub instances: Vec<FNiagaraCulledComponentInfo>,
    pub csv_stat_num_cull_proxies: String,
    pub dirty_dynamic_data_ids: Vec<u64>,
    pub dirty_render_state_ids: Vec<u64>,
}

impl UNiagaraCullProxyComponent {
    /// Construct a cull proxy with scalability disabled (`SetAllowScalability(false)`).
    pub fn new(asset_name: impl Into<String>, max_system_proxies: usize) -> Self {
        Self {
            asset_name: asset_name.into(),
            allow_scalability: false,
            paused: true,
            max_system_proxies,
            instances: Vec::new(),
            csv_stat_num_cull_proxies: String::new(),
            dirty_dynamic_data_ids: Vec::new(),
            dirty_render_state_ids: Vec::new(),
        }
    }

    /// Cull proxy renders through its registered instances rather than its own scene proxy (`CreateSceneProxy`).
    pub fn creates_own_scene_proxy(&self) -> bool {
        false
    }

    /// Dirty dynamic render data on live culled components and prune stale entries (`TickCullProxy`).
    pub fn tick_cull_proxy(&mut self) -> usize {
        self.dirty_dynamic_data_ids.clear();
        let mut idx = 0usize;
        while idx < self.instances.len() {
            if self.instances[idx].alive {
                self.dirty_dynamic_data_ids
                    .push(self.instances[idx].component_id);
                idx += 1;
            } else {
                self.instances.remove(idx);
            }
        }
        self.instances.len()
    }

    /// Register a culled component respecting `max_system_proxies` unless forced (`RegisterCulledComponent`).
    pub fn register_culled_component(&mut self, component_id: u64, force: bool) -> bool {
        if self.csv_stat_num_cull_proxies.is_empty() {
            self.csv_stat_num_cull_proxies = format!("NumCullProxies/{}", self.asset_name);
        }
        if force || self.instances.len() < self.max_system_proxies {
            self.instances.push(FNiagaraCulledComponentInfo {
                component_id,
                alive: true,
            });
            self.paused = false;
            self.dirty_render_state_ids.push(component_id);
            return true;
        }
        false
    }

    /// Unregister a culled component and pause proxy when empty (`UnregisterCulledComponent`).
    pub fn unregister_culled_component(&mut self, component_id: u64) {
        if let Some(pos) = self
            .instances
            .iter()
            .position(|info| info.component_id == component_id)
        {
            self.instances.swap_remove(pos);
        }
        if self.instances.is_empty() {
            self.paused = true;
        }
        self.dirty_render_state_ids.push(component_id);
    }
}
