use crate::{UWorld, character::ACharacter};
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Debug)]
pub struct UCharacterMovementComponent {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub acceleration: [f64; 3],
    pub orient_rotation_to_movement: bool,
    pub rotation_rate_yaw: f64,
    pub radius: f64,
    pub half_height: f64,
    pub max_walk_speed: f64,
    pub max_walk_speed_crouched: f64,
    pub crouched_half_height: f64,
    pub can_crouch: bool,
    pub standing_half_height: Option<f64>,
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
    pub max_step_height: f64,
    pub apply_gravity_while_jumping: bool,
    pub dont_fall_below_jump_z_velocity_during_jump: bool,
}

impl Default for UCharacterMovementComponent {
    /// Initialize the native character capsule, locomotion and default physics volume.
    fn default() -> Self {
        Self {
            position: [0.; 3],
            velocity: [0.; 3],
            acceleration: [0.; 3],
            orient_rotation_to_movement: false,
            rotation_rate_yaw: 360.,
            radius: 34.,
            half_height: 88.,
            max_walk_speed: 600.,
            max_walk_speed_crouched: 300.,
            crouched_half_height: 40.,
            can_crouch: false,
            standing_half_height: None,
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
            max_step_height: 45.,
            apply_gravity_while_jumping: true,
            dont_fall_below_jump_z_velocity_during_jump: true,
        }
    }
}

impl UCharacterMovementComponent {
    /// Apply component overrides belonging to the selected character class default object.
    pub fn load(bytes: &[u8], package: &FPackage, owner: i32) -> Result<Self, String> {
        Self::default()
            .apply_defaults(bytes, package, owner)
            .map_err(|e| format!("Initialize movement defaults: {e}"))
    }

    /// Apply movement and capsule overrides after inheriting the parent component templates.
    pub fn apply_defaults(
        self,
        bytes: &[u8],
        package: &FPackage,
        owner: i32,
    ) -> Result<Self, String> {
        let mut result = self;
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
                if field.name == "RotationRate" {
                    let yaw = field.data.get(8..16).ok_or("Missing rotation rate yaw")?;
                    result.rotation_rate_yaw =
                        f64::from_le_bytes(yaw.try_into().map_err(|e| format!("Yaw rate: {e}"))?);
                    if !result.rotation_rate_yaw.is_finite() {
                        return Err("Invalid yaw rate".into());
                    }
                    continue;
                }
                if field.name == "NavAgentProps" {
                    let mut archive = ue_core::archive::FArchive::new(field.data);
                    let fields =
                        FPropertyTag::fields(&mut archive, &package.names, package.summary.ue5)
                            .map_err(|e| format!("Character navigation properties: {e}"))?;
                    if let Some(flag) = fields.iter().find(|p| p.name == "bCanCrouch") {
                        if flag.types.first().map(String::as_str) != Some("BoolProperty")
                            || !flag.data.is_empty()
                        {
                            return Err("Invalid navigation crouch capability".into());
                        }
                        result.can_crouch = flag.flags & 16 != 0;
                    }
                    continue;
                }
                if matches!(
                    field.name.as_str(),
                    "bApplyGravityWhileJumping"
                        | "bDontFallBelowJumpZVelocityDuringJump"
                        | "bOrientRotationToMovement"
                ) {
                    if field.types.first().map(String::as_str) != Some("BoolProperty")
                        || !field.data.is_empty()
                    {
                        return Err(format!("Invalid movement flag {}", field.name));
                    }
                    let enabled = field.flags & 16 != 0;
                    if field.name == "bOrientRotationToMovement" {
                        result.orient_rotation_to_movement = enabled;
                    } else if field.name == "bApplyGravityWhileJumping" {
                        result.apply_gravity_while_jumping = enabled;
                    } else {
                        result.dont_fall_below_jump_z_velocity_during_jump = enabled;
                    }
                    continue;
                }
                let dst = match field.name.as_str() {
                    "CapsuleRadius" => &mut result.radius,
                    "CapsuleHalfHeight" => &mut result.half_height,
                    "CrouchedHalfHeight" => &mut result.crouched_half_height,
                    "MaxWalkSpeedCrouched" => &mut result.max_walk_speed_crouched,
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
                    "MaxStepHeight" => &mut result.max_step_height,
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
        let maximum = if !falling && self.standing_half_height.is_some() {
            self.max_walk_speed_crouched
        } else {
            self.max_walk_speed
        };
        let limit = maximum * size.min(1.);
        if speed > maximum {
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
    fn sweep(&self, world: &UWorld, dir: [f64; 3], length: f64) -> Option<chaos::FHit> {
        self.sweep_at(world, self.position, dir, length)
    }

    /// Probe a tentative capsule pose without publishing partial movement.
    fn sweep_at(
        &self,
        world: &UWorld,
        origin: [f64; 3],
        dir: [f64; 3],
        mut length: f64,
    ) -> Option<chaos::FHit> {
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
            if let Some(hit) = mesh.sweep_geom(capsule, origin, dir, length)
                && nearest.is_none_or(|old| hit.precedes(old, dir))
            {
                length = hit.distance;
                nearest = Some(hit);
            }
        }
        nearest
    }

    const FLOOR_MIN: f64 = 1.9;
    const FLOOR_MAX: f64 = 2.4;
    const FLOOR_TARGET: f64 = (Self::FLOOR_MIN + Self::FLOOR_MAX) * 0.5;

    /// Reject glancing contacts along a vertical wall when looking for support.
    fn walkable(&self, hit: chaos::FHit) -> bool {
        hit.normal[2] > 1e-5 && hit.impact_normal[2] >= self.walkable_floor_z
    }

    /// Sweep up, forward and down, committing only a supported step within the height limit.
    fn step_up(&mut self, world: &UWorld, delta: [f64; 3]) -> bool {
        let distance = delta[0].hypot(delta[1]);
        if self.max_step_height <= 0. || distance < 1e-6 {
            return false;
        }
        let down = [0., 0., -1.];
        let Some(floor) = self
            .sweep(world, down, Self::FLOOR_MAX)
            .filter(|h| self.walkable(*h))
        else {
            return false;
        };
        let height = (self.max_step_height - floor.distance).max(0.);
        let clearance = self
            .sweep(world, [0., 0., 1.], height)
            .map_or(height, |h| h.distance);
        if clearance < 1e-6 {
            return false;
        }
        let mut trial = self.position;
        trial[2] += clearance;
        let forward = [delta[0] / distance, delta[1] / distance, 0.];
        if self.sweep_at(world, trial, forward, distance).is_some() {
            return false;
        }
        trial[0] += delta[0];
        trial[1] += delta[1];
        let Some(landing) = self.sweep_at(
            world,
            trial,
            down,
            self.max_step_height + 2. * Self::FLOOR_MAX,
        ) else {
            return false;
        };
        let edge = self.radius * landing.normal[0].hypot(landing.normal[1]);
        let rise =
            clearance - landing.distance + floor.distance + self.radius * (1. - landing.normal[2]);
        if !self.walkable(landing)
            || edge >= self.radius - 0.15
            || rise > self.max_step_height + 1e-5
        {
            return false;
        }
        trial[2] -= landing.distance;
        let lift = self.sweep_at(world, trial, [0., 0., 1.], Self::FLOOR_TARGET);
        trial[2] += lift.map_or(Self::FLOOR_TARGET, |h| h.distance);
        self.position = trial;
        true
    }

    /// Project residual movement onto the surface and sweep again to stop at corners.
    fn move_along_floor(&mut self, world: &UWorld, dt: f64, grounded: bool) {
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
            if grounded && z < self.walkable_floor_z && z >= -1e-5 && self.step_up(world, delta) {
                break;
            }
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
        let mut gravity_time = dt;
        if character.jump_force_time_remaining > 0. {
            let force = dt.min(f64::from(character.jump_force_time_remaining));
            if !self.apply_gravity_while_jumping {
                gravity_time -= force;
            }
            character.jump_force_time_remaining -= force as f32;
            if character.jump_force_time_remaining <= 0. {
                character.stop_jumping();
            }
        }
        let next =
            (vz + self.gravity_z * self.gravity_scale * gravity_time).max(-self.terminal_velocity);
        let delta = vz * (dt - gravity_time) + (vz + next) * 0.5 * gravity_time;
        if delta > 0. {
            if let Some(hit) = self.sweep(world, [0., 0., 1.], delta) {
                self.position[2] += hit.distance;
                self.velocity[2] = 0.;
                return;
            }
        } else if let Some(hit) = self.sweep(
            world,
            [0., 0., -1.],
            Self::FLOOR_MAX - delta
                + if character.falling {
                    0.
                } else {
                    self.max_step_height.max(0.)
                },
        ) {
            if self.walkable(hit) {
                let gap = hit.distance;
                if !(Self::FLOOR_MIN..=Self::FLOOR_MAX).contains(&gap) {
                    self.position[2] += Self::FLOOR_TARGET - gap
                }
                self.velocity[2] = 0.;
                character.falling = false;
                character.stop_jumping();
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

    /// Preserve the walking capsule base and retry blocked expansion on later frames.
    fn update_stance(&mut self, world: &UWorld, character: &mut ACharacter) {
        let crouch = character.wants_to_crouch && self.can_crouch;
        if crouch == character.is_crouched {
            return;
        }
        let next = if crouch {
            self.crouched_half_height.max(self.radius)
        } else {
            self.standing_half_height.unwrap_or(self.half_height)
        };
        let change = next - self.half_height;
        let shift = if character.falling { 0. } else { change };
        // Translating the current capsule sweeps the entire newly occupied vertical interval.
        if change > 0. {
            let up = change + shift;
            let down = change - shift;
            if (up > 0. && self.sweep(world, [0., 0., 1.], up).is_some())
                || (down > 0. && self.sweep(world, [0., 0., -1.], down).is_some())
            {
                return;
            }
        }
        self.standing_half_height = crouch.then_some(self.half_height);
        self.position[2] += shift;
        self.half_height = next;
        character.is_crouched = crouch;
    }

    /// Consume one frame of pawn input and integrate bounded character movement steps.
    pub fn tick_component(&mut self, world: &UWorld, character: &mut ACharacter, dt: f64) {
        let input = character.pawn.consume_movement_input_vector();
        let [x, y, _] = input;
        let scale = self.max_acceleration / x.hypot(y).max(1.);
        self.acceleration = [x * scale, y * scale, 0.];
        if character.check_jump_input(dt as f32) {
            character.falling = true;
            if character.jump_current_count_pre_jump == 0
                || self.dont_fall_below_jump_z_velocity_during_jump
            {
                self.velocity[2] = self.velocity[2].max(self.jump_z_velocity);
            }
        }
        self.update_stance(world, character);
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
            self.move_along_floor(world, time, !character.falling);
            self.vertical(world, character, time);
        }
        self.physics_rotation(character, dt);
    }

    /// Turn toward constrained input while retaining yaw when the character coasts.
    fn physics_rotation(&self, character: &mut ACharacter, dt: f64) {
        let [x, y, _] = self.acceleration;
        if !self.orient_rotation_to_movement || x * x + y * y < 1e-4 {
            return;
        }
        let target = y.atan2(x).to_degrees();
        let delta = (target - character.yaw + 180.).rem_euclid(360.) - 180.;
        let rate = if self.rotation_rate_yaw < 0. {
            360.
        } else {
            (self.rotation_rate_yaw * dt).clamp(0., 360.)
        };
        character.yaw = (character.yaw + delta.clamp(-rate, rate)).rem_euclid(360.);
    }

    /// Capture the movement properties visible to the animation event graph.
    pub fn animation_snapshot(
        &self,
        character: &ACharacter,
    ) -> crate::anim_blueprint_generated_class::FAnimMovementSnapshot {
        crate::anim_blueprint_generated_class::FAnimMovementSnapshot {
            velocity: self.velocity,
            acceleration: self.acceleration,
            falling: character.falling,
            orient_rotation_to_movement: self.orient_rotation_to_movement,
            rotation: [0., character.yaw, 0.],
        }
    }
}
