use core_uobject::property::FPropertyTag;
use ue_core::transform::FTransform;

pub struct UCapsuleComponent {
    pub owner: usize,
    pub radius: f32,
    pub half_height: f32,
}

impl UCapsuleComponent {
    /// Resolve the collision capsule from the external PlayerStart actor package.
    pub fn read(bytes: &[u8], guid: [u32; 4], owner: usize) -> Result<Self, String> {
        let fields = crate::AActor::root_fields(bytes, guid, "PlayerStart", "CapsuleComponent")
            .map_err(|e| format!("Read PlayerStart collision root: {e}"))?;
        Self::player_start(owner, &fields).map_err(|e| format!("Read capsule dimensions: {e}"))
    }

    /// Apply serialized dimensions over the native PlayerStart defaults.
    pub fn player_start(owner: usize, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut capsule = Self {
            owner,
            radius: 40.,
            half_height: 92.,
        };
        for field in fields {
            let value = match field.name.as_str() {
                "CapsuleRadius" => &mut capsule.radius,
                "CapsuleHalfHeight" => &mut capsule.half_height,
                _ => continue,
            };
            if field.types.first().map(String::as_str) != Some("FloatProperty") {
                return Err(format!("Expected FloatProperty for {}", field.name));
            }
            *value = f32::from_le_bytes(
                field
                    .data
                    .try_into()
                    .map_err(|e| format!("Read {}: {e}", field.name))?,
            );
            if !value.is_finite() || *value < 0. {
                return Err(format!("Invalid {} value {value}", field.name));
            }
        }
        Ok(capsule)
    }

    /// Emit both rings, four meridians and the four longitudinal edges in world space.
    pub fn wire(&self, pose: FTransform, mut line: impl FnMut([f32; 3], [f32; 3])) {
        let scale = pose
            .scale
            .into_iter()
            .map(f64::abs)
            .fold(f64::INFINITY, f64::min);
        let height = f64::from(self.half_height) * scale;
        let radius = (f64::from(self.radius) * scale).min(height);
        if radius <= 0. {
            return;
        }
        let stem = height - radius;
        let sides = ((radius / 4.) as usize).clamp(16, 64);
        let world = |point| {
            let v = pose.rotation.rotate(point);
            std::array::from_fn(|i| (v[i] + pose.translation[i]) as f32)
        };
        for sign in [-1., 1.] {
            for plane in 0..3 {
                let count = if plane == 0 { sides } else { sides / 2 };
                let arc = if plane == 0 {
                    std::f64::consts::TAU
                } else {
                    std::f64::consts::PI
                };
                let point = |i| {
                    let (s, c) = (arc * i as f64 / count as f64).sin_cos();
                    let (a, b) = (radius * c, radius * s);
                    world(match plane {
                        0 => [a, b, sign * stem],
                        1 => [0., a, sign * (stem + b)],
                        _ => [a, 0., sign * (stem + b)],
                    })
                };
                for i in 0..count {
                    line(point(i), point(i + 1));
                }
            }
            for [x, y] in [[sign * radius, 0.], [0., sign * radius]] {
                line(world([x, y, -stem]), world([x, y, stem]));
            }
        }
    }
}
