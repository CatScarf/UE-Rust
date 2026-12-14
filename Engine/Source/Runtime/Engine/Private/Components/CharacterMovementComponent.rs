use crate::{UWorld, character::ACharacter};
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Debug)]
pub struct UCharacterMovementComponent {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub radius: f64,
    pub half_height: f64,
    pub max_walk_speed: f64,
    pub max_acceleration: f64,
    pub ground_friction: f64,
    pub braking_deceleration_walking: f64,
    pub braking_deceleration_falling: f64,
    pub falling_lateral_friction: f64,
    pub braking_friction_factor: f64,
    pub air_control: f64,
    pub jump_z_velocity: f64,
    pub gravity_scale: f64,
    pub gravity_z: f64,
    pub terminal_velocity: f64,
    pub walkable_floor_z: f64,
    pub jump_max_count: i32,
}

impl Default for UCharacterMovementComponent {
    /// Initialize the native character capsule, locomotion and default physics volume.
    fn default() -> Self {
        Self {
            position: [0.; 3],
            velocity: [0.; 3],
            radius: 34.,
            half_height: 88.,
            max_walk_speed: 600.,
            max_acceleration: 2048.,
            ground_friction: 8.,
            braking_deceleration_walking: 2048.,
            braking_deceleration_falling: 0.,
            falling_lateral_friction: 0.,
            braking_friction_factor: 2.,
            air_control: 0.05,
            jump_z_velocity: 420.,
            gravity_scale: 1.,
            gravity_z: -980.,
            terminal_velocity: 4000.,
            walkable_floor_z: 0.71,
            jump_max_count: 1,
        }
    }
}

impl UCharacterMovementComponent {
    /// Apply component overrides belonging to the selected character class default object.
    pub fn load(bytes: &[u8], package: &FPackage, owner: i32) -> Result<Self, String> {
        let mut result = Self::default();
        let cdo = package
            .exports
            .iter()
            .position(|e| e.class == owner && e.outer == 0 && e.name.starts_with("Default__"))
            .ok_or("Missing pawn defaults")?;
        let index = i32::try_from(cdo + 1).map_err(|e| format!("Pawn default index: {e}"))?;
        for export in package.exports.iter().filter(|e| e.outer == index) {
            let class = package
                .object(export.class)
                .map_err(|e| format!("Pawn component: {e}"))?;
            if !matches!(class, "CharacterMovementComponent" | "CapsuleComponent") {
                continue;
            }
            for field in FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Read {class}: {e}"))?
            {
                let dst = match field.name.as_str() {
                    "CapsuleRadius" => &mut result.radius,
                    "CapsuleHalfHeight" => &mut result.half_height,
                    "MaxWalkSpeed" => &mut result.max_walk_speed,
                    "MaxAcceleration" => &mut result.max_acceleration,
                    "GroundFriction" => &mut result.ground_friction,
                    "BrakingDecelerationWalking" => &mut result.braking_deceleration_walking,
                    "BrakingDecelerationFalling" => &mut result.braking_deceleration_falling,
                    "FallingLateralFriction" => &mut result.falling_lateral_friction,
                    "BrakingFrictionFactor" => &mut result.braking_friction_factor,
                    "AirControl" => &mut result.air_control,
                    "JumpZVelocity" => &mut result.jump_z_velocity,
                    "GravityScale" => &mut result.gravity_scale,
                    "WalkableFloorZ" => &mut result.walkable_floor_z,
                    _ => continue,
                };
                let value = f32::from_le_bytes(
                    field
                        .data
                        .try_into()
                        .map_err(|e| format!("Float {}: {e}", field.name))?,
                );
                if !value.is_finite() {
                    return Err(format!("Invalid {}", field.name));
                }
                *dst = value.into();
            }
        }
        if result.radius <= 0. || result.half_height < result.radius {
            return Err("Invalid character capsule".into());
        }
        Ok(result)
    }

    /// Apply friction and reverse acceleration in bounded braking steps.
    fn brake(&mut self, mut time: f64, friction: f64, deceleration: f64) {
        let speed = self.velocity[0].hypot(self.velocity[1]);
        if speed == 0. {
            return;
        }
        let mut remaining = speed;
        let drag = (friction * self.braking_friction_factor).max(0.);
        while time > 1e-6 {
            let dt = if drag > 0. && time > 1. / 33. {
                (0.5 * time).min(1. / 33.)
            } else {
                time
            };
            time -= dt;
            remaining -= (remaining * drag + deceleration.max(0.)) * dt;
            if remaining <= 0. {
                break;
            }
        }
        if remaining <= 0. || (deceleration > 0. && remaining <= 10.) {
            remaining = 0.
        }
        self.velocity[0] *= remaining / speed;
        self.velocity[1] *= remaining / speed;
    }

    /// Integrate planar acceleration with analog speed limits and boosted low-speed air control.
    fn calc_velocity(&mut self, dt: f64, input: [f64; 3], falling: bool) {
        let size = input[0].hypot(input[1]);
        let speed = self.velocity[0].hypot(self.velocity[1]);
        let (friction, braking) = if falling {
            (
                self.falling_lateral_friction,
                self.braking_deceleration_falling,
            )
        } else {
            (self.ground_friction, self.braking_deceleration_walking)
        };
        let control = if !falling {
            1.
        } else if speed < 25. {
            (2. * self.air_control).min(1.)
        } else {
            self.air_control
        };
        if size == 0. || control <= 0. {
            self.brake(dt, friction, braking);
            return;
        }
        let limit = self.max_walk_speed * size.min(1.);
        if speed > self.max_walk_speed {
            self.brake(dt, friction, braking);
        } else {
            for (v, x) in self.velocity[..2].iter_mut().zip(input) {
                *v += (x / size * speed - *v) * (dt * friction).min(1.);
            }
        }
        let limit = limit.max(self.velocity[0].hypot(self.velocity[1]));
        for (v, x) in self.velocity[..2].iter_mut().zip(input) {
            *v += dt * self.max_acceleration * control * x / size.max(1.);
        }
        let speed = self.velocity[0].hypot(self.velocity[1]);
        if speed > limit {
            self.velocity[0] *= limit / speed;
            self.velocity[1] *= limit / speed;
        }
    }

    /// Query the earliest blocking capsule contact across loaded static mesh components.
    fn sweep(&self, world: &UWorld, dir: [f64; 3], mut length: f64) -> Option<chaos::FHit> {
        let geometry = world.geometry.as_ref()?;
        let capsule = chaos::FCapsule {
            radius: self.radius,
            half_height: self.half_height,
        };
        let mut nearest = None;
        for (actor, shape) in world.actors.iter().zip(&geometry.components) {
            let Some(shape) = shape else { continue };
            if !actor.visible {
                continue;
            }
            let mesh = chaos::FTriangleMeshImplicitObject {
                tree: &shape.tree,
                faces: &shape.faces,
            };
            if let Some(hit) = mesh.sweep_geom(capsule, self.position, dir, length) {
                length = hit.distance;
                nearest = Some(hit);
            }
        }
        nearest
    }

    /// Project residual movement onto the surface and sweep again to stop at corners.
    fn move_along_floor(&mut self, world: &UWorld, dt: f64) {
        let mut delta = [self.velocity[0] * dt, self.velocity[1] * dt, 0.];
        for _ in 0..3 {
            let length = delta[0].hypot(delta[1]).hypot(delta[2]);
            if length < 1e-6 {
                break;
            }
            let dir = delta.map(|v| v / length);
            let hit = self.sweep(world, dir, length);
            let travel = hit.map_or(length, |h| h.distance);
            for (p, v) in self.position.iter_mut().zip(dir) {
                *p += v * travel
            }
            let Some(hit) = hit else { break };
            let [x, y, z] = hit.normal;
            let remainder = length - travel;
            delta = dir.map(|v| v * remainder);
            if z >= self.walkable_floor_z {
                delta[2] = -(delta[0] * x + delta[1] * y) / z;
            } else {
                let lateral = x * x + y * y;
                if lateral < 1e-10 {
                    break;
                }
                let into = (delta[0] * x + delta[1] * y) / lateral;
                delta[0] -= into * x;
                delta[1] -= into * y;
                let speed = (self.velocity[0] * x + self.velocity[1] * y) / lateral;
                self.velocity[0] -= speed * x;
                self.velocity[1] -= speed * y;
            }
        }
    }

    /// Integrate falling with a midpoint displacement and resolve walkable ground.
    fn vertical(&mut self, world: &UWorld, character: &mut ACharacter, dt: f64) {
        let vz = self.velocity[2];
        let next = (vz + self.gravity_z * self.gravity_scale * dt).max(-self.terminal_velocity);
        let delta = (vz + next) * 0.5 * dt;
        if delta > 0. {
            if let Some(hit) = self.sweep(world, [0., 0., 1.], delta) {
                self.position[2] += hit.distance;
                self.velocity[2] = 0.;
                return;
            }
        } else if let Some(hit) = self.sweep(world, [0., 0., -1.], 2.4 - delta) {
            if hit.normal[2] >= self.walkable_floor_z {
                let gap = hit.distance;
                if !(1.9..=2.4).contains(&gap) {
                    self.position[2] += (1.9 + 2.4) * 0.5 - gap
                }
                self.velocity[2] = 0.;
                character.falling = false;
                character.was_jumping = false;
                character.jump_current_count = 0;
                return;
            }
            if hit.distance <= -delta {
                self.position[2] -= hit.distance;
                for (v, n) in self.velocity.iter_mut().zip(hit.normal) {
                    *v -= next * hit.normal[2] * n
                }
                self.velocity[2] += next - vz;
                character.falling = true;
                return;
            }
        }
        self.position[2] += delta;
        self.velocity[2] = next;
        character.falling = true;
    }

    /// Consume one frame of pawn input and integrate bounded character movement steps.
    pub fn tick_component(&mut self, world: &UWorld, character: &mut ACharacter, dt: f64) {
        let input = character.pawn.consume_movement_input_vector();
        if character.pressed_jump
            && !character.was_jumping
            && character.jump_current_count < self.jump_max_count
            && (!character.falling || character.jump_current_count > 0 || self.jump_max_count > 1)
        {
            character.jump_current_count_pre_jump = character.jump_current_count;
            character.jump_current_count += 1;
            character.was_jumping = true;
            character.falling = true;
            self.velocity[2] = self.velocity[2].max(self.jump_z_velocity);
        }
        character.pressed_jump = false;
        let mut remaining = dt;
        for step in 0..8 {
            if remaining < 1e-6 {
                break;
            }
            let time = if step < 7 && remaining > 0.05 {
                (remaining * 0.5).min(0.05)
            } else {
                remaining
            };
            remaining -= time;
            self.calc_velocity(time, input, character.falling);
            self.move_along_floor(world, time);
            self.vertical(world, character, time);
        }
    }
}
