use crate::{camera_component::scalar, game_mode_base::FGameClass};
use core_uobject::{frame::FGeneratedClassData, property::FPropertyTag};
use std::path::Path;

#[derive(Clone, Copy)]
pub struct APlayerCameraManager {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Default for APlayerCameraManager {
    /// Initialize the desktop player camera's native pitch, yaw and roll intervals.
    fn default() -> Self {
        Self {
            min: [-89.9, 0., -89.9],
            max: [89.9, 359.999, 89.9],
        }
    }
}

impl APlayerCameraManager {
    /// Read only the default object owned by this generated class.
    fn defaults(layer: &FGeneratedClassData) -> Result<Vec<FPropertyTag<'_>>, String> {
        let cdo = layer
            .package
            .exports
            .iter()
            .find(|e| e.class == layer.owner && e.outer == 0 && e.name.starts_with("Default__"))
            .ok_or_else(|| format!("No defaults in {}", layer.package_name))?;
        FPropertyTag::read(&layer.bytes, &layer.package, cdo)
            .map_err(|e| format!("Camera defaults {}: {e}", layer.package_name))
    }

    /// Resolve the most derived player-controller camera class and apply inherited overrides.
    pub fn from_controller(content: &Path, layers: &[FGeneratedClassData]) -> Result<Self, String> {
        let mut camera = Self::default();
        for controller in layers.iter().rev() {
            let tags = Self::defaults(controller).map_err(|e| format!("Controller: {e}"))?;
            let Some(field) = tags.iter().find(|t| t.name == "PlayerCameraManagerClass") else {
                continue;
            };
            let id = field
                .object_index()
                .map_err(|e| format!("Camera manager class: {e}"))?;
            if id == 0 {
                break;
            }
            let owner = FGameClass {
                package: controller.package_name.clone(),
                name: controller
                    .package
                    .object(controller.owner)
                    .map_err(|e| format!("Controller name: {e}"))?
                    .into(),
            };
            let manager = owner
                .reference(&controller.package, id)
                .map_err(|e| format!("Camera manager: {e}"))?;
            for layer in manager
                .hierarchy(content)
                .map_err(|e| format!("Camera inheritance: {e}"))?
            {
                let tags = Self::defaults(&layer).map_err(|e| format!("Manager: {e}"))?;
                for field in tags {
                    let target = match field.name.as_str() {
                        "ViewPitchMin" => &mut camera.min[0],
                        "ViewPitchMax" => &mut camera.max[0],
                        "ViewYawMin" => &mut camera.min[1],
                        "ViewYawMax" => &mut camera.max[1],
                        "ViewRollMin" => &mut camera.min[2],
                        "ViewRollMax" => &mut camera.max[2],
                        _ => continue,
                    };
                    *target = f64::from(scalar(&field).map_err(|e| format!("Camera limit: {e}"))?)
                }
            }
            break;
        }
        Ok(camera)
    }

    /// Clamp around the midpoint of a directed angular interval, including intervals crossing zero.
    fn limit(value: f64, min: f64, max: f64) -> f64 {
        let half = (max - min).rem_euclid(360.) * 0.5;
        let center = (min + half).rem_euclid(360.);
        let mut delta = (value - center).rem_euclid(360.);
        if delta > 180. {
            delta -= 360.
        }
        (center + delta.clamp(-half, half)).rem_euclid(360.)
    }

    /// Consume the controller's complete rotation delta once per simulation update.
    pub fn process_view_rotation(&self, rotation: [f64; 3], delta: [f32; 3]) -> [f64; 3] {
        std::array::from_fn(|i| {
            Self::limit(rotation[i] + f64::from(delta[i]), self.min[i], self.max[i])
        })
    }
}
