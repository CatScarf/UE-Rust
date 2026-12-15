use super::FLevelScriptRuntime;
use crate::{character::ACharacter, character_movement::UCharacterMovementComponent};
use core_uobject::frame::FGeneratedClassData;
use ue_core::transform::{FQuat, FTransform};

#[derive(Clone)]
pub(super) struct FPlacedCharacter {
    pub character: ACharacter,
    pub movement: UCharacterMovementComponent,
    active: bool,
    arm: Option<crate::spring_arm_component::USpringArmComponent>,
    view: Option<crate::FLevelViewportInfo>,
}

impl FPlacedCharacter {
    /// Apply the movement templates in the same order as the owning generated classes.
    pub fn load(layers: &[FGeneratedClassData], pose: FTransform) -> Result<Self, String> {
        let mut movement = UCharacterMovementComponent::default();
        let mut character = ACharacter::default();
        let mut arm = None;
        for layer in layers {
            if let Some(component) =
                crate::spring_arm_component::USpringArmComponent::from_character(
                    &layer.bytes,
                    &layer.package,
                    layer.owner,
                )
                .map_err(|e| format!("Character camera {}: {e}", layer.package_name))?
            {
                arm = Some(component);
            }
            movement = movement
                .apply_defaults(&layer.bytes, &layer.package, layer.owner)
                .map_err(|e| format!("{} movement: {e}", layer.package_name))?;
            character = character
                .apply_defaults(&layer.bytes, &layer.package, layer.owner)
                .map_err(|e| format!("{} character: {e}", layer.package_name))?;
        }
        movement.position = pose.translation;
        character.yaw = pose.rotation.rotator()[1];
        character.pawn.local_player = false;
        Ok(Self {
            character,
            movement,
            active: false,
            arm,
            view: None,
        })
    }

    /// Keep unpossessed placed characters at rest until movement is explicitly requested.
    pub fn activate(&mut self) {
        self.active = true;
    }

    /// Stop consuming movement after losing the controller.
    pub fn release(&mut self) {
        self.active = false;
        self.view = None;
        self.character.pawn.local_player = false;
        self.character.pawn.consume_movement_input_vector();
        self.movement.velocity = [0.; 3];
        self.movement.acceleration = [0.; 3];
    }

    /// Advance the capsule and return any rotation chosen by the movement component.
    fn advance(&mut self, world: &crate::UWorld, pose: &mut FTransform, seconds: f32) {
        if !self.active {
            return;
        }
        self.movement.position = pose.translation;
        let mut rotation = pose.rotation.rotator();
        self.character.yaw = rotation[1];
        self.movement
            .tick_component(world, &mut self.character, seconds.into());
        pose.translation = self.movement.position;
        if self.character.yaw != rotation[1] {
            rotation[1] = self.character.yaw;
            pose.rotation = FQuat::from_rotator(rotation);
        }
    }
}

impl FLevelScriptRuntime<'_> {
    /// Track the external player class separately from level exports.
    pub fn bind_default_character(&mut self, class: &str) {
        self.input.default_class = Some(class.into());
    }

    /// Return the placed pawn currently receiving controller input.
    pub fn controlled_character(&self) -> Option<i32> {
        self.input.controlled
    }

    /// Apply changes issued by a level graph to the externally spawned player.
    pub fn update_default_player(
        &mut self,
        character: &mut ACharacter,
        movement: &mut UCharacterMovementComponent,
    ) {
        self.input.pawn_centers.insert(0, movement.position);
        if let Some(speed) = self.input.max_walk_speed.take() {
            movement.max_walk_speed = speed
        }
        character.pawn.ignore_move_input =
            self.input.ignore_move || self.input.controlled.is_some();
        character.pawn.ignore_look_input =
            self.input.ignore_look || self.input.controlled.is_some();
    }

    /// Return the player and HUD visibility requested by the cinematic graph.
    pub fn cinematic_visibility(&self) -> (bool, bool) {
        (!self.input.hide_player, !self.input.hide_hud)
    }

    /// Resolve the active camera lens after possession has changed.
    pub fn controlled_camera(&self) -> Option<&crate::camera_component::UCameraComponent> {
        let actor = self.actors.get(&self.input.controlled?)?;
        Some(&actor.data.character.as_ref()?.arm.as_ref()?.camera)
    }

    /// Return the view evaluated after character movement and camera lag.
    pub fn controlled_view(&self) -> Option<crate::FLevelViewportInfo> {
        self.actors
            .get(&self.input.controlled?)?
            .data
            .character
            .as_ref()?
            .view
    }

    /// Read the current root transform separately from any animated child meshes.
    pub fn actor_transform(&self, id: i32) -> Option<FTransform> {
        Some(self.actors.get(&id)?.data.scene.parent)
    }

    /// Run placed character physics against the current world before Blueprint updates.
    pub fn tick_world(&mut self, world: &crate::UWorld, seconds: f32) -> Result<(), String> {
        self.set_frame_delta(seconds)
            .map_err(|e| format!("Physics delta: {e}"))?;
        for actor in self.actors.values_mut().filter(|actor| !actor.destroyed) {
            if let Some(body) = &mut actor.data.character {
                body.advance(world, &mut actor.data.scene.parent, seconds);
            }
        }
        self.tick(seconds)
            .map_err(|e| format!("World scripts: {e}"))?;
        for actor in self.actors.values_mut().filter(|a| !a.destroyed) {
            let scene = &mut actor.data.scene;
            scene
                .procedural
                .solve(world, scene.slot)
                .map_err(|e| format!("Procedural contact {}: {e}", scene.slot))?;
        }
        if let Some(id) = self.input.controlled {
            let actor = self
                .actors
                .get_mut(&id)
                .ok_or("Controlled actor disappeared")?;
            let body = actor
                .data
                .character
                .as_mut()
                .ok_or("Controlled character disappeared")?;
            if let Some(arm) = &mut body.arm {
                let pose = actor.data.scene.parent;
                body.view = Some(
                    arm.view(
                        world,
                        pose,
                        body.character.pawn.control_rotation,
                        seconds.into(),
                    )
                    .map_err(|e| format!("Character {id} camera: {e}"))?,
                );
            }
        }
        Ok(())
    }

    /// Supply world time before input events query the current frame duration.
    pub fn set_frame_delta(&mut self, seconds: f32) -> Result<(), String> {
        if !seconds.is_finite() || seconds < 0. {
            return Err(format!("Invalid frame duration {seconds}"));
        }
        self.delta_seconds = seconds;
        Ok(())
    }

    /// Expose the component velocity used by the animation graph.
    pub fn character_velocity(&self, id: i32) -> Option<[f64; 3]> {
        Some(
            self.actors
                .get(&id)?
                .data
                .character
                .as_ref()?
                .movement
                .velocity,
        )
    }
}
