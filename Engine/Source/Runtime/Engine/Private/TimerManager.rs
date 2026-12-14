use std::collections::BTreeMap;

struct FTimerData {
    function: String,
    remaining: f64,
    rate: f64,
    looping: bool,
    once_per_frame: bool,
}

#[derive(Default)]
pub struct FTimerManager {
    next: i32,
    timers: BTreeMap<i32, FTimerData>,
}

impl FTimerManager {
    /// Replace an existing timer for the same object-local dynamic delegate.
    pub fn set_timer(
        &mut self,
        function: &str,
        rate: f32,
        looping: bool,
        once_per_frame: bool,
        delay: f32,
    ) -> Result<i32, String> {
        if !rate.is_finite() || !delay.is_finite() || function.is_empty() {
            return Err("Invalid script timer".into());
        }
        self.timers
            .retain(|_, entry| !entry.function.eq_ignore_ascii_case(function));
        if rate <= 0. {
            return Ok(0);
        }
        self.next = self.next.checked_add(1).ok_or("Timer handle overflow")?;
        let remaining = if delay >= 0. { delay } else { rate };
        self.timers.insert(
            self.next,
            FTimerData {
                function: function.into(),
                remaining: remaining.into(),
                rate: rate.into(),
                looping,
                once_per_frame,
            },
        );
        Ok(self.next)
    }

    /// Advance active timers while preserving fractional time across long frames.
    pub fn tick(&mut self, delta: f64) -> Result<Vec<String>, String> {
        if !delta.is_finite() || delta < 0. {
            return Err(format!("Invalid timer delta {delta}"));
        }
        let mut due = Vec::new();
        for timer in self.timers.values_mut() {
            timer.remaining -= delta;
            if timer.remaining > 0. {
                continue;
            }
            let elapsed = 1. + (-timer.remaining / timer.rate).floor();
            let count = if timer.once_per_frame || !timer.looping {
                1
            } else {
                elapsed as usize
            };
            if count > 100_000usize.saturating_sub(due.len()) {
                return Err(format!("Too many timer callbacks for {}", timer.function));
            }
            due.extend(std::iter::repeat_n(timer.function.clone(), count));
            if timer.looping {
                timer.remaining += timer.rate * elapsed
            }
        }
        self.timers
            .retain(|_, timer| timer.looping || timer.remaining > 0.);
        Ok(due)
    }
}
