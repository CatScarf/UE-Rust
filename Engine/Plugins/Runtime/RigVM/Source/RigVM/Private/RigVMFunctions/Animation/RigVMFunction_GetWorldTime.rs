use std::time::{SystemTime, UNIX_EPOCH};

/// Wall-clock world time node matching UE 6 FRigVMFunction_GetWorldTime.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionGetWorldTime {
    pub year: f32,
    pub month: f32,
    pub day: f32,
    pub week_day: f32,
    pub hours: f32,
    pub minutes: f32,
    pub seconds: f32,
    pub overall_seconds: f32,
}

impl FRigVMFunctionGetWorldTime {
    /// Populate calendar and elapsed-second fields from the current UTC system clock.
    pub fn execute(&mut self) {
        let dur = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        self.execute_from_unix_seconds(dur.as_secs_f64());
    }

    /// Deterministically populate calendar and elapsed-second fields from Unix epoch seconds.
    pub fn execute_from_unix_seconds(&mut self, unix_seconds: f64) {
        let whole_secs = unix_seconds.floor() as i64;
        let millis = ((unix_seconds - whole_secs as f64) * 1000.0).clamp(0.0, 999.999);
        let days = whole_secs.div_euclid(86_400);
        let secs_of_day = whole_secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        // 1970-01-01 was Thursday (day 3 in Monday=0..Sunday=6 UE EDayOfWeek order).
        let week_day = (days + 3).rem_euclid(7);
        self.year = year as f32;
        self.month = month as f32;
        self.day = day as f32;
        self.week_day = week_day as f32;
        self.hours = (secs_of_day / 3600) as f32;
        self.minutes = ((secs_of_day % 3600) / 60) as f32;
        self.seconds = (secs_of_day % 60) as f32 + (millis as f32) * 0.001;
        self.overall_seconds = unix_seconds as f32;
    }
}

/// Convert days since 1970-01-01 into (year, month 1..=12, day 1..=31).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}
