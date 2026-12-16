use hashbrown::{HashMap, HashSet};

use crate::niagara_sim_cache::{
    FNiagaraSimCacheDataBuffers, FNiagaraSimCacheDataBuffersLayout, UNiagaraSimCache,
};

/// Known non-deterministic particle attributes skipped by default in `FNiagaraSimCacheCompare`.
const NON_DETERMINISTIC_ATTRS: &[&str] = &["UniqueID", "ID", "MaterialRandom"];

/// Configurable tolerance-based comparator for two `UNiagaraSimCache` captures.
#[derive(Clone, Debug)]
pub struct FNiagaraSimCacheCompare {
    pub default_float_tolerance: f32,
    pub default_quaternion_tolerance: Option<f32>,
    pub b_exclude_non_deterministic_variables: bool,
    pub b_include_data_interfaces: bool,
    excluded_attributes: HashSet<String>,
    excluded_wildcards: Vec<String>,
    variable_tolerances: HashMap<String, f32>,
}

impl Default for FNiagaraSimCacheCompare {
    /// Construct a cache comparator with UE default float tolerance `0.01`.
    fn default() -> Self {
        Self {
            default_float_tolerance: 0.01,
            default_quaternion_tolerance: None,
            b_exclude_non_deterministic_variables: true,
            b_include_data_interfaces: true,
            excluded_attributes: HashSet::new(),
            excluded_wildcards: Vec::new(),
            variable_tolerances: HashMap::new(),
        }
    }
}

impl FNiagaraSimCacheCompare {
    /// Exclude an attribute by exact variable name.
    pub fn add_exclude_attribute(&mut self, attribute_name: impl Into<String>) {
        self.excluded_attributes.insert(attribute_name.into());
    }

    /// Exclude all attributes matching a glob wildcard (`*` and `?`).
    pub fn add_exclude_attributes_by_wildcard(&mut self, wildcard: impl Into<String>) {
        self.excluded_wildcards.push(wildcard.into());
    }

    /// Override float tolerance for every variable in `cache` matching `type_name`.
    pub fn set_tolerance_by_type(
        &mut self,
        cache: &UNiagaraSimCache,
        type_name: &str,
        tolerance: f32,
    ) {
        for layout in std::iter::once(&cache.system_layout).chain(cache.emitter_layouts.iter()) {
            for var in &layout.variables {
                if var.variable.type_name == type_name {
                    self.variable_tolerances
                        .insert(var.variable.name.clone(), tolerance);
                }
            }
        }
    }

    /// Override float tolerance for every variable in `cache` whose name matches `wildcard`.
    pub fn set_tolerance_by_name(
        &mut self,
        cache: &UNiagaraSimCache,
        wildcard: &str,
        tolerance: f32,
    ) {
        for layout in std::iter::once(&cache.system_layout).chain(cache.emitter_layouts.iter()) {
            for var in &layout.variables {
                if wildcard_match(wildcard, &var.variable.name) {
                    self.variable_tolerances
                        .insert(var.variable.name.clone(), tolerance);
                }
            }
        }
    }

    /// Compare two simulation caches frame-by-frame, returning `Err(diff)` on mismatch.
    pub fn compare(&self, lhs: &UNiagaraSimCache, rhs: &UNiagaraSimCache) -> Result<(), String> {
        if lhs.get_num_frames() != rhs.get_num_frames() {
            return Err(format!(
                "Frame count mismatch: lhs={} rhs={}",
                lhs.get_num_frames(),
                rhs.get_num_frames()
            ));
        }
        if lhs.get_num_emitters() != rhs.get_num_emitters() {
            return Err(format!(
                "Emitter count mismatch: lhs={} rhs={}",
                lhs.get_num_emitters(),
                rhs.get_num_emitters()
            ));
        }

        for frame_idx in 0..lhs.get_num_frames() {
            let lf = &lhs.cache_frames[frame_idx];
            let rf = &rhs.cache_frames[frame_idx];
            self.compare_buffers(
                frame_idx,
                "System",
                &lhs.system_layout,
                &rhs.system_layout,
                &lf.system_data.system_data_buffers,
                &rf.system_data.system_data_buffers,
            )?;
            for em_idx in 0..lhs.get_num_emitters() {
                self.compare_buffers(
                    frame_idx,
                    &lhs.emitter_layouts[em_idx].layout_name,
                    &lhs.emitter_layouts[em_idx],
                    &rhs.emitter_layouts[em_idx],
                    &lf.emitter_data[em_idx].particle_data_buffers,
                    &rf.emitter_data[em_idx].particle_data_buffers,
                )?;
            }
        }
        Ok(())
    }

    /// Return true when `name` should be skipped due to exclusion rules.
    fn is_excluded(&self, name: &str) -> bool {
        if self.b_exclude_non_deterministic_variables && NON_DETERMINISTIC_ATTRS.contains(&name) {
            return true;
        }
        if self.excluded_attributes.contains(name) {
            return true;
        }
        self.excluded_wildcards
            .iter()
            .any(|pat| wildcard_match(pat, name))
    }

    /// Return the effective float comparison tolerance for `var_name` and `type_name`.
    fn tolerance_for(&self, var_name: &str, type_name: &str) -> f32 {
        if let Some(&tol) = self.variable_tolerances.get(var_name) {
            return tol;
        }
        if let Some(qtol) = self.default_quaternion_tolerance
            && (type_name.contains("Quat") || type_name == "FQuat4f")
        {
            return qtol;
        }
        self.default_float_tolerance
    }

    /// Compare one layout's buffers between `lhs` and `rhs` at `frame_idx`.
    fn compare_buffers(
        &self,
        frame_idx: usize,
        scope: &str,
        lhs_layout: &FNiagaraSimCacheDataBuffersLayout,
        rhs_layout: &FNiagaraSimCacheDataBuffersLayout,
        lhs_bufs: &FNiagaraSimCacheDataBuffers,
        rhs_bufs: &FNiagaraSimCacheDataBuffers,
    ) -> Result<(), String> {
        if lhs_bufs.num_instances != rhs_bufs.num_instances {
            return Err(format!(
                "Frame {frame_idx} [{scope}] instance count mismatch: lhs={} rhs={}",
                lhs_bufs.num_instances, rhs_bufs.num_instances
            ));
        }
        let n = lhs_bufs.num_instances as usize;
        for lvar in &lhs_layout.variables {
            let name = &lvar.variable.name;
            if self.is_excluded(name) {
                continue;
            }
            let Some(rvar) = rhs_layout.find_variable(name) else {
                return Err(format!(
                    "Frame {frame_idx} [{scope}] variable '{name}' missing in rhs cache"
                ));
            };
            let tol = self.tolerance_for(name, &lvar.variable.type_name);
            for comp in 0..lvar.float_count as usize {
                for inst in 0..n {
                    let lv = lhs_bufs
                        .read_float(lvar.float_offset as usize + comp, inst)
                        .unwrap_or(0.0);
                    let rv = rhs_bufs
                        .read_float(rvar.float_offset as usize + comp, inst)
                        .unwrap_or(0.0);
                    if (lv - rv).abs() > tol {
                        return Err(format!(
                            "Frame {frame_idx} [{scope}] '{name}'[{inst}].{comp} diff: {lv} vs {rv} (tol={tol})"
                        ));
                    }
                }
            }
            for comp in 0..lvar.int32_count as usize {
                for inst in 0..n {
                    let l_idx = (lvar.int32_offset as usize + comp) * n + inst;
                    let r_idx = (rvar.int32_offset as usize + comp) * n + inst;
                    let lv = lhs_bufs.int32_data.get(l_idx).copied().unwrap_or(0);
                    let rv = rhs_bufs.int32_data.get(r_idx).copied().unwrap_or(0);
                    if lv != rv {
                        return Err(format!(
                            "Frame {frame_idx} [{scope}] '{name}'[{inst}].{comp} int mismatch: {lv} vs {rv}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Match `text` against a simple `*` and `?` wildcard pattern.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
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
