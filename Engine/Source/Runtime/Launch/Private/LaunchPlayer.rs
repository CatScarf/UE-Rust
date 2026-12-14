use core_uobject::package::FPackage;
use enhanced_input::{
    UEnhancedInputActionDelegateBinding, UEnhancedInputComponent,
    UEnhancedInputLocalPlayerSubsystem, UEnhancedPlayerInput,
};
use std::path::Path;
use ue_engine::{
    FLevelViewportInfo, UWorld, character::ACharacter,
    character_movement::UCharacterMovementComponent, game_mode_base::AGameModeBase,
};

struct FInputClass {
    bytes: Vec<u8>,
    package: FPackage,
    binding: UEnhancedInputActionDelegateBinding,
}

pub struct FPlayerAssets {
    classes: Vec<FInputClass>,
    player: UEnhancedPlayerInput,
    movement: UCharacterMovementComponent,
    rotation: [f64; 3],
    defaults: ACharacter,
}

pub struct FLocalPlayer<'a> {
    components: Vec<UEnhancedInputComponent<'a>>,
    callbacks: usize,
    input: &'a mut UEnhancedPlayerInput,
    movement: &'a mut UCharacterMovementComponent,
    rotation: [f64; 3],
    character: ACharacter,
    last: Option<std::time::Instant>,
}

impl FPlayerAssets {
    /// Resolve the same configured game classes for a play session in a loaded editor map.
    pub fn from_project(project: &Path, world: &UWorld) -> Result<Self, String> {
        Self::from_project_at(project, world, None)
            .map_err(|e| format!("Default player start: {e}"))
    }

    /// Accept the active viewport transform for a play-from-camera session.
    pub fn from_project_at(
        project: &Path,
        world: &UWorld,
        start: Option<FLevelViewportInfo>,
    ) -> Result<Self, String> {
        let root = project.parent().ok_or("Missing project directory")?;
        let content = root.join("Content");
        let config = ue_core::config::FConfigFile::read(&root.join("Config/DefaultEngine.ini"))
            .map_err(|e| format!("Game configuration: {e}"))?;
        let game = AGameModeBase::for_world(&content, &config, world)
            .map_err(|e| format!("Game mode: {e}"))?;
        let mut assets = Self::spawn(&content, &game, world, start)
            .map_err(|e| format!("Player startup: {e}"))?;
        assets.movement.gravity_z = world
            .settings
            .gravity_z(&config)
            .map_err(|e| format!("Player gravity: {e}"))?;
        Ok(assets)
    }
    /// Load the selected Blueprint classes and choose an available world partition player start.
    pub fn load(content: &Path, game: &AGameModeBase, world: &UWorld) -> Result<Self, String> {
        Self::spawn(content, game, world, None).map_err(|e| format!("Map player start: {e}"))
    }

    /// Resolve the initial pawn transform before running Blueprint startup.
    fn spawn(
        content: &Path,
        game: &AGameModeBase,
        world: &UWorld,
        start: Option<FLevelViewportInfo>,
    ) -> Result<Self, String> {
        let (position, rotation) = if let Some(view) = start {
            (
                view.cam_position.map(f64::from),
                view.cam_rotation.map(f64::from),
            )
        } else {
            let partition = world.partition.as_ref().ok_or("Missing player partition")?;
            let start = partition
                .capsules
                .first()
                .ok_or("No PlayerStart in this world")?;
            let pose = partition
                .transforms
                .get(start.owner)
                .ok_or("Missing PlayerStart transform")?;
            (pose.translation, pose.rotation.rotator())
        };
        let (controller, table, index) = game
            .player_controller_class
            .load(content)
            .map_err(|e| format!("Controller: {e}"))?;
        let context =
            UEnhancedInputLocalPlayerSubsystem::startup(content, &controller, &table, index)
                .map_err(|e| format!("BeginPlay: {e}"))?;
        let mut layers = Vec::new();
        game.default_pawn_class
            .visit_defaults(content, |_, bytes, package, owner| {
                layers.push((bytes, package, owner));
                Ok(false)
            })
            .map_err(|e| format!("Pawn inheritance: {e}"))?;
        let mut movement = UCharacterMovementComponent::default();
        let mut defaults = ACharacter::default();
        let mut classes = Vec::new();
        for (bytes, package, owner) in layers.into_iter().rev() {
            movement = movement
                .apply_defaults(&bytes, &package, owner)
                .map_err(|e| format!("Movement class {owner}: {e}"))?;
            defaults = defaults
                .apply_defaults(&bytes, &package, owner)
                .map_err(|e| format!("Character class {owner}: {e}"))?;
            if let Some(binding) = UEnhancedInputActionDelegateBinding::load(&bytes, &package)
                .map_err(|e| format!("Input class {owner}: {e}"))?
                .into_iter()
                .find(|b| b.owner == owner && !b.bindings.is_empty())
            {
                classes.push(FInputClass {
                    bytes,
                    package,
                    binding,
                });
            }
        }
        if classes.is_empty() {
            return Err("No pawn input bindings in class hierarchy".into());
        }
        movement.position = position;
        defaults.can_ever_crouch = movement.can_crouch;
        tracing::info!(class=%game.default_pawn_class.name, mappings=context.mappings.len(),location=?movement.position,?rotation,half_height=movement.half_height,air_control=movement.air_control,"Spawned local player");
        Ok(Self {
            classes,
            player: UEnhancedPlayerInput::new(context),
            movement,
            rotation,
            defaults,
        })
    }

    /// Keep linked script frames alive for the full game window lifetime.
    pub fn bind(&mut self) -> Result<FLocalPlayer<'_>, String> {
        let mut components = Vec::with_capacity(self.classes.len());
        for layer in &self.classes {
            components.push(
                layer
                    .binding
                    .bind(&layer.bytes, &layer.package)
                    .map_err(|e| format!("Possess input class {}: {e}", layer.binding.owner))?,
            );
        }
        let mut character = self.defaults.clone();
        character.pawn.local_player = true;
        Ok(FLocalPlayer {
            components,
            callbacks: 0,
            input: &mut self.player,
            movement: &mut self.movement,
            rotation: self.rotation,
            character,
            last: None,
        })
    }
}

impl FLocalPlayer<'_> {
    /// Inspect simulated movement and delegate execution without duplicating player startup.
    pub fn movement_state(&self) -> (&UCharacterMovementComponent, &ACharacter, usize) {
        (self.movement, &self.character, self.callbacks)
    }

    /// Dispatch mouse buttons and transient axes through the active game viewport.
    pub fn viewport_input(
        &mut self,
        viewport: &ue_engine::FSceneViewport<'_>,
        event: &application_core::Event,
    ) -> Result<bool, String> {
        use application_core::Event;
        if !viewport.captured() {
            return Ok(false);
        }
        match *event {
            Event::RawMouse(mouse) => {
                let [x, y] = viewport.raw_delta(mouse);
                self.mouse(x, y);
                mouse.buttons(|key, down| self.keyboard(key, down));
                if mouse.wheel != 0. {
                    self.input
                        .input_key("MouseWheelAxis", [f64::from(mouse.wheel), 0., 0.]);
                }
            }
            Event::Button(down, ..) => self.keyboard(1, down),
            Event::RightButton(down, ..) => self.keyboard(2, down),
            Event::MiddleButton(down, ..) => self.keyboard(4, down),
            Event::DoubleClick(..) => self.keyboard(1, true),
            Event::Pointer(..) => {
                if let Some((x, y)) = viewport
                    .pointer_delta()
                    .map_err(|e| format!("Player pointer: {e}"))?
                {
                    self.mouse(x, y);
                }
            }
            Event::Wheel(steps, ..) => {
                self.input
                    .input_key("MouseWheelAxis", [f64::from(steps), 0., 0.]);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Translate printable Win32 virtual keys and navigation keys into engine key names.
    pub fn keyboard(&mut self, code: usize, down: bool) {
        let mut ascii = [0; 4];
        let key = match code {
            0x41..=0x5a => char::from(code as u8).encode_utf8(&mut ascii),
            1 => "LeftMouseButton",
            2 => "RightMouseButton",
            4 => "MiddleMouseButton",
            5 => "ThumbMouseButton",
            6 => "ThumbMouseButton2",
            32 => "SpaceBar",
            37 => "Left",
            38 => "Up",
            39 => "Right",
            40 => "Down",
            13 => "Enter",
            9 => "Tab",
            8 => "BackSpace",
            _ => return,
        };
        self.input
            .input_key(key, [f64::from(u8::from(down)), 0., 0.]);
    }

    /// Feed relative cursor movement in the engine's positive-up mouse axis convention.
    pub fn mouse(&mut self, dx: i32, dy: i32) {
        self.input
            .input_key("Mouse2D", [f64::from(dx), -f64::from(dy), 0.]);
    }

    /// Drop stale input and elapsed time when the game window loses focus.
    pub fn blur(&mut self) {
        self.input.flush_pressed_keys();
        self.last = None;
    }

    /// Dispatch Blueprint delegates, consume pawn movement and produce a first-person view.
    pub fn tick(&mut self, world: &UWorld) -> Result<FLevelViewportInfo, String> {
        let now = std::time::Instant::now();
        let dt = self
            .last
            .replace(now)
            .map_or(0., |last| now.duration_since(last).as_secs_f64());
        self.tick_delta(world, dt)
            .map_err(|e| format!("Local player frame: {e}"))
    }

    /// Run one game frame using the supplied simulation time.
    pub fn tick_delta(&mut self, world: &UWorld, dt: f64) -> Result<FLevelViewportInfo, String> {
        let (s, c) = self.rotation[1].to_radians().sin_cos();
        self.character.pawn.forward = [c, s, 0.];
        self.character.pawn.right = [-s, c, 0.];
        self.callbacks = self
            .input
            .evaluate(dt as f32, |action, instance| {
                let mut count = 0;
                for component in &mut self.components {
                    count += component
                        .dispatch(&mut self.character, action, instance)
                        .map_err(|e| format!("Dispatch pawn action {action}: {e}"))?;
                }
                Ok(count)
            })
            .map_err(|e| format!("Player tick: {e}"))?;
        let delta = std::mem::take(&mut self.character.pawn.rotation_input);
        self.rotation[0] = (self.rotation[0] + f64::from(delta[0])).clamp(-89.9, 89.9);
        self.rotation[1] = (self.rotation[1] + f64::from(delta[1])).rem_euclid(360.);
        self.movement.tick_component(world, &mut self.character, dt);
        let mut location = self.movement.position;
        location[2] += self
            .character
            .eye_height(self.movement.crouched_half_height);
        Ok(FLevelViewportInfo {
            cam_position: location.map(|x| x as f32),
            cam_rotation: self.rotation.map(|x| x as f32),
        })
    }
}
