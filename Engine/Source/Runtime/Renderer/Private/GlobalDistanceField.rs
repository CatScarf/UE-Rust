use ue_engine::scalability::FLumenSceneViewSettings;

/// Lumen uses the same clipmap limit as the global distance field shader parameters.
const MAX_CLIPMAPS: u32 = 6;

/// Resolve a Lumen clipmap half-extent in world units.
pub fn clipmap_extent(settings: FLumenSceneViewSettings, level: i32) -> f32 {
    settings.clipmap_extent() * 2f32.powi(level)
}

/// Extend the base clipmap set to cover the requested scene view distance.
pub fn num_global_distance_field_clipmaps(settings: FLumenSceneViewSettings, distance: f32) -> u32 {
    let mut count = settings.num_clipmaps.min(MAX_CLIPMAPS);
    if clipmap_extent(settings, count as i32 + 1) <= distance {
        count += 2;
    } else if clipmap_extent(settings, count as i32) <= distance {
        count += 1;
    }
    (count + u32::from(settings.fast_camera)).min(MAX_CLIPMAPS)
}

#[derive(Default)]
pub struct FGlobalDistanceFieldViewStateData {
    previous: Option<([f64; 3], f32)>,
    velocity_offset: [f64; 3],
    frozen_origin: Option<[f64; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLumenSceneView {
    pub origin: [f64; 3],
    pub max_card_distance: f32,
}

impl FGlobalDistanceFieldViewStateData {
    /// Advance the velocity accumulator using world time and the largest clipmap.
    fn update_velocity(
        &mut self,
        settings: FLumenSceneViewSettings,
        origin: [f64; 3],
        time: f32,
        clipmaps: u32,
    ) {
        if let Some((previous, timestamp)) = self
            .previous
            .filter(|&(_, last)| settings.fast_camera && time >= last)
        {
            let retention = settings.velocity_decay().powf(time - timestamp);
            self.velocity_offset = std::array::from_fn(|i| {
                self.velocity_offset[i] * f64::from(retention) + (origin[i] - previous[i])
            });
            if clipmaps > 0 {
                self.clamp_offset(clipmap_extent(settings, clipmaps as i32 - 1));
            }
        } else {
            self.velocity_offset = [0.; 3];
        }
        self.previous = Some((origin, time));
    }

    /// Bound drift per axis so that the view stays inside the tracked volume.
    fn clamp_offset(&mut self, extent: f32) {
        let limit = extent * 0.75;
        self.velocity_offset = self
            .velocity_offset
            .map(|v| f64::from((v as f32).clamp(-limit, limit)));
    }

    /// Resolve the persistent card camera independently from the raster projection.
    pub fn update(
        &mut self,
        settings: FLumenSceneViewSettings,
        origin: [f64; 3],
        time: f32,
        distance: f32,
        hardware_culling: bool,
    ) -> FLumenSceneView {
        let count = num_global_distance_field_clipmaps(settings, distance);
        let extent = clipmap_extent(settings, count as i32 - 1);
        self.update_velocity(settings, origin, time, count);
        let camera = if settings.update_view_origin {
            self.frozen_origin = None;
            std::array::from_fn(|i| origin[i] + self.velocity_offset[i])
        } else {
            *self.frozen_origin.get_or_insert(origin)
        };
        FLumenSceneView {
            origin: camera,
            max_card_distance: if hardware_culling {
                settings.culling_radius()
            } else {
                extent
            },
        }
    }
}
