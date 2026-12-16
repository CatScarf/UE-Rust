use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::FEnvQueryItem;
use ue_core::transform::FVector;

/// Bounding-volume containment EQS test matching UE 6 UEnvQueryTest_Volume.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryTest_Volume {
    pub base: UEnvQueryTest,
    pub volume_class_name: String,
    pub skip_test_if_no_volumes: bool,
}

impl Default for UEnvQueryTest_Volume {
    /// Initialize volume containment test.
    fn default() -> Self {
        Self {
            base: UEnvQueryTest {
                work_on_float_values: false,
                ..UEnvQueryTest::default()
            },
            volume_class_name: String::new(),
            skip_test_if_no_volumes: false,
        }
    }
}

impl UEnvQueryTest_Volume {
    /// Filter items against axis-aligned volume bounds `(min, max)`.
    pub fn run_test(&self, items: &mut [FEnvQueryItem], volumes: &[(FVector, FVector)]) {
        if volumes.is_empty() && self.skip_test_if_no_volumes {
            return;
        }
        for item in items.iter_mut() {
            if item.is_discarded {
                continue;
            }
            let inside = volumes.iter().any(|(vmin, vmax)| {
                item.location[0] >= vmin[0]
                    && item.location[0] <= vmax[0]
                    && item.location[1] >= vmin[1]
                    && item.location[1] <= vmax[1]
                    && item.location[2] >= vmin[2]
                    && item.location[2] <= vmax[2]
            });
            if !self.base.passes_bool_filter(inside) {
                item.discard();
            }
        }
    }
}
