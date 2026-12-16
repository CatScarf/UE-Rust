use crate::bt_decorator::UBTDecorator;

/// Fixed-duration branch cooldown decorator matching UE 6 UBTDecorator_Cooldown.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_Cooldown {
    pub base: UBTDecorator,
    pub cool_down_time: f32,
    pub last_use_timestamp: f64,
}

impl Default for UBTDecorator_Cooldown {
    /// Initialize cooldown decorator with UE 6 default 5.0s cooldown.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            cool_down_time: 5.0,
            last_use_timestamp: f64::NEG_INFINITY,
        }
    }
}

impl UBTDecorator_Cooldown {
    /// Return true when cooldown has elapsed at `world_time`.
    pub fn can_execute(&self, world_time: f64) -> bool {
        let raw = (world_time - self.last_use_timestamp) >= self.cool_down_time as f64;
        self.base.apply_inversion(raw)
    }

    /// Record branch deactivation timestamp to start cooldown.
    pub fn on_node_deactivation(&mut self, world_time: f64) {
        self.last_use_timestamp = world_time;
    }
}
