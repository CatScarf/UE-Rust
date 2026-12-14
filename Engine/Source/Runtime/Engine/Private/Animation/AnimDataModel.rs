use core_uobject::{package::FPackage, property::FPropertyTag};
use movie_scene::FMovieSceneFloatChannel;
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

pub struct FBoneAnimationTrack {
    pub name: String,
    channels: [Option<FMovieSceneFloatChannel>; 9],
}

impl FBoneAnimationTrack {
    /// Bind the three static-array slots of each translation, rotation and scale property.
    pub(super) fn read(row: &[FPropertyTag<'_>], pkg: &FPackage) -> Result<Self, String> {
        let mut name = None;
        let mut channels = std::array::from_fn(|_| None);
        for field in row {
            let base = match field.name.as_str() {
                "ParameterName" => {
                    let control = pkg
                        .names
                        .resolve(&mut FArchive::new(field.data))
                        .map_err(|e| format!("Control name: {e}"))?;
                    name = Some(
                        control
                            .strip_suffix("_CONTROL")
                            .ok_or_else(|| format!("Unsupported FK control {control}"))?
                            .to_owned(),
                    );
                    continue;
                }
                "Translation" => 0,
                "Rotation" => 3,
                "Scale" => 6,
                _ => continue,
            };
            if field.index >= 3
                || field.types.get(1).map(String::as_str) != Some("MovieSceneFloatChannel")
            {
                return Err(format!("Invalid {} channel {}", field.name, field.index));
            }
            let slot = &mut channels[base + field.index];
            if slot.is_some() {
                return Err(format!("Duplicate {} channel {}", field.name, field.index));
            }
            *slot = Some(
                FMovieSceneFloatChannel::read(field.data)
                    .map_err(|e| format!("{}[{}]: {e}", field.name, field.index))?,
            );
        }
        Ok(Self {
            name: name.ok_or("Missing FK parameter name")?,
            channels,
        })
    }

    /// Evaluate an integer bone key using local defaults for absent channels.
    pub(super) fn sample(&self, frame: f64, base: FTransform) -> Result<FTransform, String> {
        let [pitch, yaw, roll] = base.rotation.rotator();
        let [x, y, z] = base.translation;
        let [sx, sy, sz] = base.scale;
        let mut values = [x, y, z, roll, pitch, yaw, sx, sy, sz];
        for (axis, channel) in self.channels.iter().enumerate() {
            if let Some(curve) = channel
                && let Some(value) = curve
                    .evaluate(frame)
                    .map_err(|e| format!("{} axis {axis}: {e}", self.name))?
            {
                values[axis] = value;
            }
        }
        let [x, y, z, roll, pitch, yaw, sx, sy, sz] = values;
        Ok(FTransform {
            translation: [x, y, z],
            rotation: FQuat::from_rotator([pitch, yaw, roll]),
            scale: [sx, sy, sz],
        })
    }
}
