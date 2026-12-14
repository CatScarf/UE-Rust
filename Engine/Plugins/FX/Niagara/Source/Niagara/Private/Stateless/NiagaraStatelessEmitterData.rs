use super::{FSystemAsset, Tag, distribution::scalar};
use ue_core::archive::FArchive;

pub(super) enum Schedule {
    Rate(f32),
    Burst { time: f32, count: u32 },
}

pub(super) struct FSpawnInfo {
    pub schedule: Schedule,
    pub duration: f32,
    pub looping: bool,
}

impl FSystemAsset<'_> {
    /// Bind a single deterministic rate or burst source to its native loop settings.
    pub(super) fn spawn_info(&self, tags: &[Tag<'_>]) -> Result<FSpawnInfo, String> {
        let pkg = &self.package;
        let state =
            crate::nested(pkg, tags, "EmitterState").map_err(|e| format!("Loop settings: {e}"))?;
        let looping = if state.iter().any(|t| t.name == "LoopBehavior") {
            let mode =
                crate::name(pkg, &state, "LoopBehavior").map_err(|e| format!("Loop mode: {e}"))?;
            match mode.rsplit("::").next() {
                Some("Infinite") => true,
                Some("Once") => false,
                _ => return Err(format!("Unsupported loop {mode}")),
            }
        } else {
            true
        };
        let duration = self
            .distribution(&state, "LoopDuration", [1.])
            .map_err(|e| format!("Loop time: {e}"))?;
        let delay = self
            .distribution(&state, "LoopDelay", [0.])
            .map_err(|e| format!("Loop delay: {e}"))?;
        if duration.min != duration.max
            || duration.min[0] <= 0.
            || delay.min != [0.]
            || delay.max != [0.]
        {
            return Err("Expected constant loops without delay".into());
        }
        let duration = duration.min[0];
        let rows = crate::rows(pkg, tags, "SpawnInfos", "NiagaraStatelessSpawnInfo")
            .map_err(|e| format!("Spawn list: {e}"))?;
        let [row] = rows.as_slice() else {
            return Err("Expected one stateless spawn source".into());
        };
        if row.iter().any(|t| match t.name.as_str() {
            "bEnabled" => t.flags & 16 == 0,
            "bSpawnProbabilityEnabled" | "bLoopCountLimitEnabled" => t.flags & 16 != 0,
            _ => false,
        }) {
            return Err("Unsupported conditional spawn".into());
        }
        let kind = crate::name(pkg, row, "Type").map_err(|e| format!("Spawn type: {e}"))?;
        let schedule = if kind.ends_with("::Rate") {
            let rate = self
                .distribution(row, "Rate", [0.])
                .map_err(|e| format!("Spawn rate: {e}"))?;
            if rate.min != rate.max || rate.min[0] <= 0. {
                return Err("Invalid constant rate".into());
            }
            Schedule::Rate(rate.min[0])
        } else if kind.ends_with("::Burst") {
            let amount =
                crate::nested(pkg, row, "Amount").map_err(|e| format!("Burst count: {e}"))?;
            let value = |key: &str| -> Result<i32, String> {
                let Some(t) = amount.iter().find(|t| t.name == key) else {
                    return Ok(1);
                };
                FArchive::new(t.data)
                    .i32(key)
                    .map_err(|e| format!("Burst {key}: {e}"))
            };
            let count = value("Min").map_err(|e| format!("Lower count: {e}"))?;
            let upper = value("Max").map_err(|e| format!("Upper count: {e}"))?;
            let time = scalar(row, "SpawnTime", 0.).map_err(|e| format!("Burst time: {e}"))?;
            if count != upper || count <= 0 || !(0.0..duration).contains(&time) {
                return Err(format!("Unsupported burst {count}..{upper} at {time}"));
            }
            Schedule::Burst {
                time,
                count: count as u32,
            }
        } else {
            return Err(format!("Unsupported spawn source {kind}"));
        };
        Ok(FSpawnInfo {
            looping,
            duration,
            schedule,
        })
    }
}

impl FSpawnInfo {
    /// Report the last possible particle lifetime for a one-shot source.
    pub fn end(&self, max_life: f32) -> f32 {
        if self.looping {
            return f32::INFINITY;
        }
        match self.schedule {
            Schedule::Rate(rate) => (self.duration * rate).floor() / rate + max_life,
            Schedule::Burst { time, .. } => time + max_life,
        }
    }

    /// Intersect the age window with spawn indices, excluding expired loops and future births.
    pub fn visit(
        &self,
        age: f32,
        max_life: f32,
        mut emit: impl FnMut(u32, f32),
    ) -> Result<(), String> {
        if !age.is_finite() || age < 0. {
            return Err("Invalid simulation age".into());
        }
        let first = (age - max_life).max(0.);
        let (start, stop, amount, interval, offset) = match self.schedule {
            Schedule::Rate(rate) => {
                let end = if self.looping {
                    age
                } else {
                    age.min(self.duration)
                };
                (
                    (first * rate).floor() as u64,
                    (end * rate).floor() as u64,
                    1,
                    rate.recip(),
                    rate.recip(),
                )
            }
            Schedule::Burst { time, count } => {
                if age < time {
                    return Ok(());
                }
                let end = if self.looping {
                    ((age - time) / self.duration).floor() as u64 + 1
                } else {
                    1
                };
                (
                    ((first - time) / self.duration).ceil().max(0.) as u64,
                    end,
                    count,
                    self.duration,
                    time,
                )
            }
        };
        if stop.saturating_sub(start).saturating_mul(u64::from(amount)) > 1 << 20 {
            return Err("Particle window exceeds capacity".into());
        }
        for index in start..stop {
            let birth = offset + index as f32 * interval;
            let base = (index as u32).wrapping_mul(amount);
            for local in 0..amount {
                emit(base.wrapping_add(local), (age - birth).max(0.))
            }
        }
        Ok(())
    }
}
