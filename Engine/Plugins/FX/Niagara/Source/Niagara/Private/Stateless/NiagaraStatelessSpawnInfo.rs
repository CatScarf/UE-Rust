/// Stateless emitter spawn mode matching `ENiagaraStatelessSpawnInfoType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraStatelessSpawnInfoType {
    #[default]
    Burst,
    Rate,
}

/// Scalar range input with optional binding/expression override (`FNiagaraDistributionRangeFloat` / `Int`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FStatelessSpawnDistributionRange {
    pub min: f32,
    pub max: f32,
    pub is_binding: bool,
    pub is_expression: bool,
}

/// Stateless emitter spawn rule matching UE `FNiagaraStatelessSpawnInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraStatelessSpawnInfo {
    pub enabled: bool,
    pub spawn_type: ENiagaraStatelessSpawnInfoType,
    pub spawn_time: FStatelessSpawnDistributionRange,
    pub amount: FStatelessSpawnDistributionRange,
    pub rate: FStatelessSpawnDistributionRange,
}

impl Default for FNiagaraStatelessSpawnInfo {
    /// Create an enabled burst spawn rule at `t = 0` with amount `1`.
    fn default() -> Self {
        Self {
            enabled: true,
            spawn_type: ENiagaraStatelessSpawnInfoType::Burst,
            spawn_time: FStatelessSpawnDistributionRange::default(),
            amount: FStatelessSpawnDistributionRange {
                min: 1.0,
                max: 1.0,
                is_binding: false,
                is_expression: false,
            },
            rate: FStatelessSpawnDistributionRange::default(),
        }
    }
}

impl FNiagaraStatelessSpawnInfo {
    /// Validate spawn rule against optional `loop_duration` matching `FNiagaraStatelessSpawnInfo::IsValid`.
    pub fn is_valid(&self, loop_duration: Option<f32>) -> bool {
        if !self.enabled {
            return false;
        }
        match self.spawn_type {
            ENiagaraStatelessSpawnInfoType::Burst => {
                if !self.spawn_time.is_binding && !self.spawn_time.is_expression {
                    let earliest = self.spawn_time.min.min(self.spawn_time.max);
                    let latest = self.spawn_time.min.max(self.spawn_time.max);
                    let limit = loop_duration.unwrap_or(earliest + 1.0e-8);
                    if latest < 0.0 || earliest >= limit {
                        return false;
                    }
                }
                if self.amount.is_binding || self.amount.is_expression {
                    return true;
                }
                ((self.amount.min as i32) + (self.amount.max as i32)) > 0
            }
            ENiagaraStatelessSpawnInfoType::Rate => {
                self.rate.is_binding
                    || self.rate.is_expression
                    || (self.rate.min + self.rate.max) > 0.0
            }
        }
    }
}
