use std::collections::{BTreeMap, BTreeSet};

/// Scalability profile gameplay tag constants matching `NiagaraScalabilitySettings.cpp`.
pub const TAG_SCALABILITY_PROFILE_CRITICAL: &str = "Niagara.ScalabilityProfile.Critical";
/// High importance scalability profile tag.
pub const TAG_SCALABILITY_PROFILE_HIGH: &str = "Niagara.ScalabilityProfile.High";
/// Medium importance scalability profile tag.
pub const TAG_SCALABILITY_PROFILE_MEDIUM: &str = "Niagara.ScalabilityProfile.Medium";
/// Low importance scalability profile tag.
pub const TAG_SCALABILITY_PROFILE_LOW: &str = "Niagara.ScalabilityProfile.Low";

/// Requested PSO precache priority boost matching `ENiagaraSystemPSOPrecachingPriorityBoost`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSystemPsoPrecachingPriorityBoost {
    #[default]
    None,
    High,
    Highest,
}

/// Effective PSO precache priority matching `EPSOPrecachePriority`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EPsoPrecachePriority {
    #[default]
    Medium,
    High,
    Highest,
}

/// PSO precaching settings matching `FNiagaraSystemPSOPrecacheSettings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSystemPsoPrecacheSettings {
    pub precache_priority_boost: ENiagaraSystemPsoPrecachingPriorityBoost,
}

impl FNiagaraSystemPsoPrecacheSettings {
    /// Resolve effective PSO priority applying `fx.Niagara.PSOPrecache.LimitPriorityBoost` (`GetPriorityBoost`).
    pub fn get_priority_boost(&self, limit_priority_boost: bool) -> EPsoPrecachePriority {
        match self.precache_priority_boost {
            ENiagaraSystemPsoPrecachingPriorityBoost::Highest => {
                if limit_priority_boost {
                    EPsoPrecachePriority::High
                } else {
                    EPsoPrecachePriority::Highest
                }
            }
            ENiagaraSystemPsoPrecachingPriorityBoost::High => EPsoPrecachePriority::High,
            ENiagaraSystemPsoPrecachingPriorityBoost::None => EPsoPrecachePriority::Medium,
        }
    }
}

/// Single readiness profile entry inside `UNiagaraSystemReadinessSettings`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraReadinessSettingsProfile {
    pub pso_precache: FNiagaraSystemPsoPrecacheSettings,
    pub scalability_updates: u32,
}

impl FNiagaraReadinessSettingsProfile {
    /// Notify profile of a scalability refresh matching `OnScalabilityUpdate`.
    pub fn on_scalability_update(&mut self) {
        self.scalability_updates += 1;
    }
}

/// Hierarchical readiness profile asset matching `UNiagaraSystemReadinessSettings`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraSystemReadinessSettings {
    pub asset_id: u64,
    pub parent_id: Option<u64>,
    pub profiles: BTreeMap<String, FNiagaraReadinessSettingsProfile>,
}

impl UNiagaraSystemReadinessSettings {
    /// Propagate scalability updates across all local profiles (`OnScalabilityUpdate`).
    pub fn on_scalability_update(&mut self) {
        for profile in self.profiles.values_mut() {
            profile.on_scalability_update();
        }
    }

    /// Detect circular parent chains and clear `parent_id` if a cycle is found (`PostEditChangeProperty`).
    pub fn validate_parent_chain(
        &mut self,
        assets: &BTreeMap<u64, UNiagaraSystemReadinessSettings>,
    ) -> bool {
        let mut seen = BTreeSet::new();
        seen.insert(self.asset_id);
        let mut curr = self.parent_id;
        while let Some(pid) = curr {
            if !seen.insert(pid) {
                self.parent_id = None;
                return false;
            }
            curr = assets.get(&pid).and_then(|a| a.parent_id);
        }
        true
    }

    /// Look up a profile tag locally, falling back through parent chain (`Find`).
    pub fn find_profile<'a>(
        &'a self,
        profile_tag: &str,
        assets: &'a BTreeMap<u64, UNiagaraSystemReadinessSettings>,
    ) -> Option<&'a FNiagaraReadinessSettingsProfile> {
        if let Some(found) = self.profiles.get(profile_tag) {
            return Some(found);
        }
        let mut seen = BTreeSet::new();
        seen.insert(self.asset_id);
        let mut curr = self.parent_id;
        while let Some(pid) = curr {
            if !seen.insert(pid) {
                break;
            }
            let parent = assets.get(&pid)?;
            if let Some(found) = parent.profiles.get(profile_tag) {
                return Some(found);
            }
            curr = parent.parent_id;
        }
        None
    }
}
