use crate::compiled_data::ENiagaraSimTarget;
use hashbrown::HashSet;

/// Parsed `SystemName:EmitterName` reference matching `FNiagaraEmitterNameSettingsRef`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FNiagaraEmitterNameSettingsRef {
    pub system_name: String,
    pub emitter_name: String,
}

impl FNiagaraEmitterNameSettingsRef {
    /// Parse `"SystemName:EmitterName"` matching UE `FNiagaraEmitterNameSettingsRef(FStringView)`.
    pub fn parse(pair: &str) -> Self {
        if let Some(sep_idx) = pair.find(':')
            && pair.len() > sep_idx + 1
        {
            return Self {
                system_name: pair[..sep_idx].to_string(),
                emitter_name: pair[sep_idx + 1..].to_string(),
            };
        }
        Self::default()
    }

    /// Return true when both system and emitter names are non-empty matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.system_name.is_empty() && !self.emitter_name.is_empty()
    }
}

/// Hardware/RHI environment queried during `FNiagaraComponentSettings::UpdateSettings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraHardwareEnvironment {
    pub allow_gpu_particles: bool,
    pub rhi_name: String,
    pub rhi_adapter_name: String,
    pub os_label: String,
    pub os_version: String,
    pub cpu_brand: String,
    pub gpu_brand: String,
    pub float16_uav_supported: bool,
}

impl Default for FNiagaraHardwareEnvironment {
    /// Construct a permissive hardware environment with GPU particles and Float16 UAV enabled.
    fn default() -> Self {
        Self {
            allow_gpu_particles: true,
            rhi_name: "D3D12".to_string(),
            rhi_adapter_name: "GenericAdapter".to_string(),
            os_label: "Windows".to_string(),
            os_version: "10".to_string(),
            cpu_brand: "GenericCPU".to_string(),
            gpu_brand: "GenericGPU".to_string(),
            float16_uav_supported: true,
        }
    }
}

/// Emitter properties checked by `IsEmitterAllowedToRun`.
#[derive(Clone, Debug)]
pub struct FNiagaraEmitterAllowCheck<'a> {
    pub system_name: &'a str,
    pub emitter_name: &'a str,
    pub sim_target: ENiagaraSimTarget,
    pub gpu_resolved_di_types: &'a [String],
    pub total_half_components: u32,
}

/// Runtime deny-list and GPU capability gate matching UE `FNiagaraComponentSettings`.
#[derive(Clone, Debug)]
pub struct FNiagaraComponentSettingsState {
    pub needs_settings_update: bool,
    pub use_system_deny_list: bool,
    pub use_emitter_deny_list: bool,
    pub allow_gpu_emitters: bool,
    pub allow_gpu_compute_float16: bool,
    pub gpu_emitter_check_float16_support: bool,
    pub system_deny_list: HashSet<String>,
    pub emitter_deny_list: HashSet<FNiagaraEmitterNameSettingsRef>,
    pub gpu_emitter_deny_list: HashSet<FNiagaraEmitterNameSettingsRef>,
    pub gpu_data_interface_deny_list: HashSet<String>,
    pub gpu_rhi_deny_list_string: String,
    pub gpu_rhi_adapter_deny_list_string: String,
    pub gpu_deny_list_string: String,
    pub scalability_update_count: u32,
}

impl Default for FNiagaraComponentSettingsState {
    /// Construct default component settings with GPU emitters and Float16 enabled.
    fn default() -> Self {
        Self {
            needs_settings_update: true,
            use_system_deny_list: false,
            use_emitter_deny_list: false,
            allow_gpu_emitters: true,
            allow_gpu_compute_float16: true,
            gpu_emitter_check_float16_support: true,
            system_deny_list: HashSet::new(),
            emitter_deny_list: HashSet::new(),
            gpu_emitter_deny_list: HashSet::new(),
            gpu_data_interface_deny_list: HashSet::new(),
            gpu_rhi_deny_list_string: String::new(),
            gpu_rhi_adapter_deny_list_string: String::new(),
            gpu_deny_list_string: String::new(),
            scalability_update_count: 0,
        }
    }
}

impl FNiagaraComponentSettingsState {
    /// Update `fx.Niagara.SetSystemDenyList` and trigger scalability refresh on change.
    pub fn update_system_deny_list(&mut self, csv: &str) -> bool {
        let changed = parse_name_set(csv, &mut self.system_deny_list);
        self.use_system_deny_list = !self.system_deny_list.is_empty();
        if changed {
            self.scalability_update_count += 1;
        }
        changed
    }

    /// Update emitter, GPU emitter, and GPU DI deny lists matching `UpdateEmitterDenyList`.
    pub fn update_emitter_deny_list(
        &mut self,
        emitter_csv: &str,
        gpu_emitter_csv: &str,
        gpu_di_csv: &str,
    ) -> bool {
        let mut changed = parse_emitter_ref_set(emitter_csv, &mut self.emitter_deny_list);
        changed |= parse_emitter_ref_set(gpu_emitter_csv, &mut self.gpu_emitter_deny_list);
        changed |= parse_name_set(gpu_di_csv, &mut self.gpu_data_interface_deny_list);
        self.use_emitter_deny_list = !self.emitter_deny_list.is_empty()
            || !self.gpu_emitter_deny_list.is_empty()
            || !self.gpu_data_interface_deny_list.is_empty();
        if changed {
            self.scalability_update_count += 1;
        }
        changed
    }

    /// Mark hardware deny-list settings dirty matching `RequestUpdateSettings`.
    pub fn request_update_settings(&mut self) {
        self.needs_settings_update = true;
    }

    /// Evaluate RHI/adapter/hardware deny lists and Float16 UAV support matching `UpdateSettings`.
    pub fn update_settings(&mut self, env: &FNiagaraHardwareEnvironment) -> bool {
        if !self.needs_settings_update {
            return false;
        }
        self.needs_settings_update = false;

        let mut should_allow_gpu = env.allow_gpu_particles;
        if should_allow_gpu && !self.gpu_rhi_deny_list_string.is_empty() {
            let banned = self
                .gpu_rhi_deny_list_string
                .split(',')
                .filter(|s| !s.is_empty())
                .any(|pat| matches_wildcard(&env.rhi_name, pat));
            if banned {
                should_allow_gpu = false;
            }
        }
        if should_allow_gpu && !self.gpu_rhi_adapter_deny_list_string.is_empty() {
            let banned = self
                .gpu_rhi_adapter_deny_list_string
                .split(',')
                .filter(|s| !s.is_empty())
                .any(|pat| matches_wildcard(&env.rhi_adapter_name, pat));
            if banned {
                should_allow_gpu = false;
            }
        }
        if should_allow_gpu && !self.gpu_deny_list_string.is_empty() {
            let categories = [
                env.os_label.as_str(),
                env.os_version.as_str(),
                env.cpu_brand.as_str(),
                env.gpu_brand.as_str(),
            ];
            for ban_rule in self
                .gpu_deny_list_string
                .split('+')
                .filter(|s| !s.is_empty())
            {
                let fields: Vec<&str> = ban_rule.split(',').collect();
                if fields.len() == 4 {
                    let matched = fields
                        .iter()
                        .zip(&categories)
                        .all(|(&pat, &val)| pat.is_empty() || matches_wildcard(val, pat));
                    if matched {
                        should_allow_gpu = false;
                        break;
                    }
                }
            }
        }

        let mut needs_scalability_update = false;
        if self.allow_gpu_emitters != should_allow_gpu {
            self.allow_gpu_emitters = should_allow_gpu;
            needs_scalability_update = true;
        }
        let float16_ok = if self.gpu_emitter_check_float16_support {
            env.float16_uav_supported
        } else {
            true
        };
        if self.allow_gpu_compute_float16 != float16_ok {
            self.allow_gpu_compute_float16 = float16_ok;
            needs_scalability_update = true;
        }
        if needs_scalability_update {
            self.scalability_update_count += 1;
        }
        needs_scalability_update
    }

    /// Check whether `system_name` is permitted to run matching `IsSystemAllowedToRun`.
    pub fn is_system_allowed_to_run(&self, system_name: &str) -> bool {
        if self.use_system_deny_list {
            !self.system_deny_list.contains(system_name)
        } else {
            true
        }
    }

    /// Check whether an emitter is permitted to run matching `IsEmitterAllowedToRun`.
    pub fn is_emitter_allowed_to_run(&self, check: &FNiagaraEmitterAllowCheck<'_>) -> bool {
        if self.use_emitter_deny_list {
            let emitter_ref = FNiagaraEmitterNameSettingsRef {
                system_name: check.system_name.to_string(),
                emitter_name: check.emitter_name.to_string(),
            };
            if self.emitter_deny_list.contains(&emitter_ref) {
                return false;
            }
            if check.sim_target == ENiagaraSimTarget::GPUComputeSim {
                if self.gpu_emitter_deny_list.contains(&emitter_ref) {
                    return false;
                }
                if !self.gpu_data_interface_deny_list.is_empty()
                    && check
                        .gpu_resolved_di_types
                        .iter()
                        .any(|ty| self.gpu_data_interface_deny_list.contains(ty))
                {
                    return false;
                }
            }
        }

        if !self.allow_gpu_emitters {
            return check.sim_target != ENiagaraSimTarget::GPUComputeSim;
        }
        if !self.allow_gpu_compute_float16 && check.sim_target == ENiagaraSimTarget::GPUComputeSim {
            return check.total_half_components == 0;
        }
        true
    }
}

/// Parse comma-separated names into `out_set` and return true if membership changed.
fn parse_name_set(csv: &str, out_set: &mut HashSet<String>) -> bool {
    let mut next: HashSet<String> = HashSet::new();
    for item in csv.split(',').filter(|s| !s.is_empty()) {
        next.insert(item.to_string());
    }
    let changed = next != *out_set;
    *out_set = next;
    changed
}

/// Parse comma-separated `System:Emitter` pairs into `out_set` and return true if membership changed.
fn parse_emitter_ref_set(csv: &str, out_set: &mut HashSet<FNiagaraEmitterNameSettingsRef>) -> bool {
    let mut next: HashSet<FNiagaraEmitterNameSettingsRef> = HashSet::new();
    for item in csv.split(',').filter(|s| !s.is_empty()) {
        let parsed = FNiagaraEmitterNameSettingsRef::parse(item);
        if parsed.is_valid() {
            next.insert(parsed);
        }
    }
    let changed = next != *out_set;
    *out_set = next;
    changed
}

/// Case-insensitive `*` and `?` wildcard matcher matching UE `FString::MatchesWildcard`.
pub fn matches_wildcard(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}
