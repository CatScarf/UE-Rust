#[path = "LaunchEffects.rs"]
mod effects;
pub use effects::FNiagaraWorldManager;
#[path = "LaunchEngineLoop.rs"]
mod engine_loop;
pub use ai_module as navigation;
use core_uobject::package::FPackage;
pub use engine_loop::{load_map, load_world};
use enhanced_input::{
    FPlayerControllerScript, UEnhancedInputActionDelegateBinding, UEnhancedInputComponent,
    UEnhancedPlayerInput,
};
use std::path::Path;
use ue_core::transform::{FQuat, FTransform};
use ue_engine::player_camera_manager::APlayerCameraManager;
use ue_engine::skeletal_mesh_component::{
    FCharacterAnimation, FCharacterMeshAssets, FCharacterMeshDefaults,
};
use ue_engine::spring_arm_component::USpringArmComponent;
use ue_engine::{
    FLevelViewportInfo, UWorld, character::ACharacter,
    character_movement::UCharacterMovementComponent, game_mode_base::AGameModeBase,
};

#[path = "LaunchPlayerController.rs"]
mod controller;
#[path = "LaunchPlayerInput.rs"]
mod legacy;

enum FPlayerRouting<'a> {
    Native(Box<controller::FControllerSession<'a>>),
    Enhanced {
        controller: Box<FPlayerControllerScript<'a>>,
        input: Box<UEnhancedPlayerInput>,
    },
    Legacy(Box<legacy::FPlayerInputSession<'a>>),
}

struct FInputClass {
    bytes: Vec<u8>,
    package: FPackage,
    binding: UEnhancedInputActionDelegateBinding,
}

pub struct FPlayerAssets {
    native: Option<controller::FControllerAssets>,
    legacy: Option<legacy::FPlayerInputAssets>,
    classes: Vec<FInputClass>,
    controllers: Vec<core_uobject::frame::FGeneratedClassData>,
    content: std::path::PathBuf,
    near_clip: f32,
    aspect_axis: ue_engine::camera_stack_types::EAspectRatioAxisConstraint,
    spring_arm: Option<USpringArmComponent>,
    camera_manager: APlayerCameraManager,
    movement: UCharacterMovementComponent,
    rotation: [f64; 3],
    defaults: ACharacter,
    meshes: Option<FCharacterMeshAssets>,
}

pub struct FLocalPlayer<'a> {
    components: Vec<UEnhancedInputComponent<'a>>,
    callbacks: usize,
    pub path: navigation::UPathFollowingComponent,
    pub effects: effects::FNiagaraWorldManager,
    particles: niagara::FNiagaraRendererMeshes,
    sprites: niagara::FNiagaraRendererSprites,
    cursor: Option<ue_core::FIntPoint>,
    projection: Option<ue_engine::FSceneView>,
    routing: FPlayerRouting<'a>,
    movement: &'a mut UCharacterMovementComponent,
    rotation: [f64; 3],
    character: ACharacter,
    animation: Option<FCharacterAnimation<'a>>,
    proxy: Option<renderer::FSkeletalMeshSceneProxy>,
    content: &'a Path,
    near_clip: f32,
    aspect_axis: ue_engine::camera_stack_types::EAspectRatioAxisConstraint,
    spring_arm: Option<USpringArmComponent>,
    camera_manager: APlayerCameraManager,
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
        if let Some(value) = config
            .values("/Script/Engine.Engine", "NearClipPlane")
            .last()
        {
            assets.near_clip = value
                .parse()
                .map_err(|e| format!("NearClipPlane {value}: {e}"))?;
            if !assets.near_clip.is_finite() || assets.near_clip <= 0. {
                return Err(format!("Invalid NearClipPlane {value}"));
            }
        }
        assets.aspect_axis =
            ue_engine::camera_stack_types::EAspectRatioAxisConstraint::read(&config)
                .map_err(|e| format!("Player projection settings: {e}"))?;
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
        let controllers = game
            .player_controller_class
            .hierarchy(content)
            .map_err(|e| format!("Controller classes: {e}"))?;

        let camera_manager = APlayerCameraManager::from_controller(content, &controllers)
            .map_err(|e| format!("Player camera: {e}"))?;
        let layers = game
            .default_pawn_class
            .hierarchy(content)
            .map_err(|e| format!("Pawn classes: {e}"))?;
        let native = if layers.is_empty() && game.default_pawn_class.name == "DefaultPawn" {
            Some(
                controller::FControllerAssets::load(content, world)
                    .map_err(|e| format!("Native pawn input: {e}"))?,
            )
        } else {
            None
        };
        let mut movement = UCharacterMovementComponent::default();
        let mut defaults = ACharacter::default();
        let mut meshes = FCharacterMeshDefaults::default();
        let mut spring_arm = None;
        let mut classes = Vec::new();
        let mut classic = Vec::new();
        for core_uobject::frame::FGeneratedClassData {
            bytes,
            package,
            owner,
            package_name,
        } in layers
        {
            if let Some(arm) = USpringArmComponent::from_character(&bytes, &package, owner)
                .map_err(|e| format!("Camera components: {e}"))?
            {
                spring_arm = Some(arm)
            }
            meshes
                .apply(&bytes, &package, owner)
                .map_err(|e| format!("Mesh class {owner}: {e}"))?;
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
            } else {
                classic.push(core_uobject::frame::FGeneratedClassData {
                    bytes,
                    package,
                    owner,
                    package_name,
                });
            }
        }
        let legacy = if classes.is_empty()
            && classic.iter().any(|c| {
                c.package.exports.iter().any(|e| {
                    e.outer == c.owner
                        && matches!(
                            c.package.object(e.class),
                            Ok("InputAxisDelegateBinding"
                                | "InputKeyDelegateBinding"
                                | "InputActionDelegateBinding")
                        )
                })
            }) {
            Some(
                legacy::FPlayerInputAssets::load(content, world, classic)
                    .map_err(|e| format!("Player input: {e}"))?,
            )
        } else {
            None
        };
        let (position, rotation) = if let Some(view) = start {
            (
                view.cam_position.map(f64::from),
                view.cam_rotation.map(f64::from),
            )
        } else {
            let start = game
                .choose_player_start(world, &movement)
                .map_err(|e| format!("Choose start: {e}"))?;
            (start.translation, start.rotation.rotator())
        };
        if start.is_none() && native.is_none() {
            movement
                .spawn_at(world, position)
                .map_err(|e| format!("Possess player start: {e}"))?;
        } else {
            movement.position = position;
        }
        defaults.yaw = rotation[1];
        let meshes = meshes
            .load(content)
            .map_err(|e| format!("Spawn character meshes: {e}"))?;
        defaults.can_ever_crouch = movement.can_crouch;
        tracing::info!(class=%game.default_pawn_class.name, controller_layers=controllers.len(),location=?movement.position,?rotation,half_height=movement.half_height,air_control=movement.air_control,"Spawned local player");
        Ok(Self {
            legacy,
            native,
            classes,
            controllers,
            content: content.to_owned(),
            near_clip: 10.,
            aspect_axis: Default::default(),
            spring_arm,
            camera_manager,
            movement,
            rotation,
            defaults,
            meshes,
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
        let routing = if let Some(assets) = &mut self.native {
            FPlayerRouting::Native(Box::new(
                assets
                    .bind(&self.controllers)
                    .map_err(|e| format!("Player controller: {e}"))?,
            ))
        } else if let Some(assets) = &mut self.legacy {
            FPlayerRouting::Legacy(Box::new(
                assets
                    .bind()
                    .map_err(|e| format!("Legacy possession: {e}"))?,
            ))
        } else {
            let mut controller = FPlayerControllerScript::bind(&self.content, &self.controllers)
                .map_err(|e| format!("Possess controller: {e}"))?;
            let context = controller
                .take_mappings()
                .map_err(|e| format!("Bind initial mappings: {e}"))?
                .ok_or("Missing initial mappings")?;
            FPlayerRouting::Enhanced {
                controller: Box::new(controller),
                input: Box::new(UEnhancedPlayerInput::new(context)),
            }
        };
        let animation = self
            .meshes
            .as_ref()
            .map(|assets| assets.bind(&self.content, self.movement.animation_snapshot(&character)))
            .transpose()
            .map_err(|e| format!("Bind character animation: {e}"))?;
        Ok(FLocalPlayer {
            proxy: None,
            content: &self.content,
            near_clip: self.near_clip,
            aspect_axis: self.aspect_axis,
            spring_arm: self.spring_arm.clone(),
            camera_manager: self.camera_manager,
            animation,
            components,
            callbacks: 0,
            path: Default::default(),
            effects: Default::default(),
            particles: Default::default(),
            sprites: Default::default(),
            cursor: None,
            projection: None,
            routing,
            movement: &mut self.movement,
            rotation: self.rotation,
            character,
            last: None,
        })
    }
}

impl FLocalPlayer<'_> {
    /// Return the view limits of the possessed controller.
    pub fn camera_manager(&self) -> &APlayerCameraManager {
        &self.camera_manager
    }

    /// Expose the active third-person camera for viewport tracking and scene diagnostics.
    pub fn spring_arm(&self) -> Option<&USpringArmComponent> {
        self.spring_arm.as_ref()
    }

    /// Resolve the lens in the same order as the camera transform.
    pub fn camera(&self) -> Option<&ue_engine::camera_component::UCameraComponent> {
        if let FPlayerRouting::Legacy(p) = &self.routing
            && let Some(camera) = p.level().controlled_camera()
        {
            return Some(camera);
        }
        self.spring_arm
            .as_ref()
            .map(|arm| &arm.camera)
            .or_else(|| {
                self.animation
                    .as_ref()
                    .and_then(|a| a.components().find_map(|m| m.camera()))
            })
            .or_else(|| match &self.routing {
                FPlayerRouting::Native(session) => session.level.target_camera(),
                FPlayerRouting::Legacy(session) => session.camera(),
                _ => None,
            })
    }

    /// Return the unadjusted horizontal projection scale for authored camera previews.
    pub fn camera_zoom(&self) -> f32 {
        self.camera()
            .map_or(1., |c| (c.field_of_view.to_radians() * 0.5).tan().recip())
    }

    /// Apply the active lens to both viewport rendering and input deprojection.
    pub fn configure_view(&self, view: &mut ue_engine::FSceneView, pose: FLevelViewportInfo) {
        ue_engine::camera_stack_types::FMinimalViewInfo {
            pose,
            camera: self.camera(),
            axis: self.aspect_axis,
        }
        .apply(view);
        if let FPlayerRouting::Legacy(player) = &self.routing
            && let Some(mode) = player.view_mode()
        {
            view.mode = mode
        }
    }

    /// Resolve the player mesh and immutable surface textures before starting the frame clock.
    pub fn prepare_character(&mut self) -> Result<(), String> {
        let Some(animation) = &self.animation else {
            return Ok(());
        };
        if self.proxy.is_none() {
            self.proxy = Some(
                renderer::FSkeletalMeshSceneProxy::new(animation, self.content)
                    .map_err(|e| format!("Create character proxy: {e}"))?,
            );
        }
        Ok(())
    }

    /// Submit the player pose after movement, optionally initializing a headless draw.
    pub fn draw_character(
        &mut self,
        world: &UWorld,
        view: &ue_engine::FSceneView,
    ) -> Result<Option<renderer::FRHIMeshPreview>, String> {
        self.prepare_character()
            .map_err(|e| format!("Player resources: {e}"))?;
        if self.animation.is_none()
            && self.effects.sprites.values().all(Vec::is_empty)
            && self.effects.ribbons.values().all(Vec::is_empty)
        {
            return Ok(None);
        }
        let proxy = self.proxy.get_or_insert_with(Default::default);
        proxy
            .draw_dynamic(
                self.animation.as_ref(),
                world,
                view,
                self.near_clip,
                |frame| {
                    self.particles
                        .append(self.content, view.origin, self.effects.particles(), frame)
                        .map_err(|e| format!("Draw effects: {e}"))?;
                    let mut volume = None;
                    self.sprites
                        .append_lit(
                            self.content,
                            view,
                            &self.effects.sprites,
                            frame,
                            |position, normal, intensity| {
                                let grid = if let Some(grid) = volume.as_mut() {
                                    grid
                                } else {
                                    volume.insert(
                                        renderer::FTranslucencyLightingVolume::new(world, view)
                                            .map_err(|e| format!("Create sprite lighting: {e}"))?,
                                    )
                                };
                                Ok(grid.sample(position, normal, intensity))
                            },
                        )
                        .map_err(|e| format!("Draw sprite effects: {e}"))?;
                    self.sprites
                        .append_ribbons(self.content, view, &self.effects.ribbons, frame)
                        .map_err(|e| format!("Draw ribbons: {e}"))
                },
            )
            .map_err(|e| format!("Draw local character: {e}"))
    }

    /// Inspect posed character components after the latest movement update.
    pub fn animation(&self) -> Option<&FCharacterAnimation<'_>> {
        self.animation.as_ref()
    }

    /// Inspect simulated movement and delegate execution without duplicating player startup.
    pub fn movement_state(&self) -> (&UCharacterMovementComponent, &ACharacter, usize) {
        (self.movement, &self.character, self.callbacks)
    }

    /// Determine whether gameplay needs an absolute cursor instead of relative capture.
    pub fn show_cursor(&self) -> bool {
        match &self.routing {
            FPlayerRouting::Native(p) => p.level.show_cursor(),
            FPlayerRouting::Enhanced { controller, .. } => controller.show_cursor(),
            FPlayerRouting::Legacy(p) => p.level().show_cursor(),
        }
    }

    /// Select the platform hand cursor for a Blueprint request inside the player view.
    pub fn hand_cursor(&self) -> bool {
        matches!(&self.routing,FPlayerRouting::Native(session) if session.level.current_cursor()==9)
    }

    /// Keep the rendered projection for hit tests on the next input frame.
    pub fn set_view(&mut self, view: &ue_engine::FSceneView) {
        if self.show_cursor() {
            self.projection = Some(view.clone())
        }
    }

    /// Store the absolute pointer in the coordinate space of the last game view.
    pub fn pointer(&mut self, point: ue_core::FIntPoint) {
        self.cursor = Some(point)
    }

    /// Inspect navigation and effect requests issued by the last controller update.
    pub fn controller_state(&mut self) -> &ue_engine::pawn::APlayerController {
        match &mut self.routing {
            FPlayerRouting::Enhanced { controller, .. } => controller.player(),
            FPlayerRouting::Native(p) => &p.controller,
            FPlayerRouting::Legacy(p) => &p.controller,
        }
    }

    /// Synchronize game instance changes before drawing the view.
    pub fn publish(&self, world: &mut UWorld) -> Result<(), String> {
        if let FPlayerRouting::Native(p) = &self.routing {
            p.level
                .publish(world)
                .map_err(|e| format!("Publish controller: {e}"))?;
        }
        if let FPlayerRouting::Legacy(p) = &self.routing {
            p.publish(world).map_err(|e| format!("Player scene: {e}"))?
        }
        Ok(())
    }

    /// Return the editor scene to its pre-play component state.
    pub fn restore(&mut self, world: &mut UWorld) -> Result<(), String> {
        if let FPlayerRouting::Native(p) = &mut self.routing {
            p.restore(world)
                .map_err(|e| format!("End controller play: {e}"))?
        }
        if let FPlayerRouting::Legacy(p) = &mut self.routing {
            p.restore(world).map_err(|e| format!("End play: {e}"))?
        }
        Ok(())
    }

    /// Place game UI inside the physical bounds of the corresponding scene viewport.
    pub fn draw_hud(
        &self,
        list: &mut slate_core::FSlateWindowElementList,
        bounds: slate_core::Rect,
    ) -> Result<(), String> {
        let mut layer =
            slate_core::FSlateWindowElementList::new(list.bounds.width(), list.bounds.height());
        if let Some(camera) = self.camera()
            && camera.constrain_aspect_ratio
        {
            use slate_core::Rect;
            let frame = ue_engine::camera_stack_types::FMinimalViewInfo::constrain(
                bounds,
                camera.aspect_ratio,
            );
            for bar in [
                Rect::new(bounds.min.x, bounds.min.y, bounds.max.x, frame.min.y),
                Rect::new(bounds.min.x, frame.max.y, bounds.max.x, bounds.max.y),
                Rect::new(bounds.min.x, frame.min.y, frame.min.x, frame.max.y),
                Rect::new(frame.max.x, frame.min.y, bounds.max.x, frame.max.y),
            ] {
                if bar.width() > 0 && bar.height() > 0 {
                    layer.fill(bar, 0xff000000)
                }
            }
        }
        if let FPlayerRouting::Legacy(p) = &self.routing
            && p.level().cinematic_visibility().1
        {
            p.paint(&mut layer, bounds)
                .map_err(|e| format!("Player HUD: {e}"))?;
        }
        list.viewport_layer(bounds, layer)
            .map_err(|e| format!("HUD composition: {e}"))?;
        Ok(())
    }

    /// Query text from an attached player widget.
    pub fn widget_text(&self, name: &str) -> Option<&str> {
        match &self.routing {
            FPlayerRouting::Legacy(p) => p.text(name),
            _ => None,
        }
    }

    /// Accumulate vertical wheel input in the active input stack.
    fn wheel(&mut self, steps: f32) {
        match &mut self.routing {
            FPlayerRouting::Enhanced { input, .. } => {
                input.input_key("MouseWheelAxis", [steps.into(), 0., 0.]);
            }
            FPlayerRouting::Native(p) => p.input.input_wheel(steps),
            FPlayerRouting::Legacy(p) => p.input.input_wheel(steps),
        }
    }

    /// Dispatch mouse buttons and transient axes through the active game viewport.
    pub fn viewport_input(
        &mut self,
        viewport: &ue_engine::FSceneViewport<'_>,
        event: &application_core::Event,
    ) -> Result<bool, String> {
        use application_core::Event;
        if self.show_cursor() {
            match *event {
                Event::Pointer(x, y)
                | Event::Button(_, x, y, _)
                | Event::RightButton(_, x, y)
                | Event::MiddleButton(_, x, y)
                | Event::DoubleClick(x, y, _) => self.pointer(ue_core::FIntPoint { x, y }),
                Event::PointerLeave => {
                    self.blur();
                    return Ok(true);
                }
                Event::RawMouse(_) => return Ok(false),
                _ => {}
            }
            if matches!(event, Event::Pointer(..)) {
                return Ok(true);
            }
        } else if !viewport.captured() {
            return Ok(false);
        }
        match *event {
            Event::ToggleDrawer => self.keyboard(32, true),
            Event::AltKey(key) | Event::ShiftNavigation(key) => self.keyboard(key, true),
            Event::ShiftKey(key) if key != 0x70 => self.keyboard(key, true),
            Event::RawMouse(mouse) => {
                let [x, y] = viewport.raw_delta(mouse);
                self.mouse(x, y);
                mouse.buttons(|key, down| self.keyboard(key, down));
                if mouse.wheel != 0. {
                    self.wheel(mouse.wheel);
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
                self.wheel(steps);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Translate printable Win32 virtual keys and navigation keys into engine key names.
    pub fn keyboard(&mut self, code: usize, down: bool) {
        let Some(key) = input_core::FInputKeyManager::key_from_codes(code) else {
            return;
        };
        match &mut self.routing {
            FPlayerRouting::Enhanced { input, .. } => {
                input.input_key(key, [f64::from(u8::from(down)), 0., 0.]);
            }
            FPlayerRouting::Native(p) => {
                p.input.input_key(key, down);
                if key == "LeftMouseButton" {
                    p.button(self.cursor, down)
                }
            }
            FPlayerRouting::Legacy(p) => p.input.input_key(key, down),
        }
    }

    /// Feed relative cursor movement in the engine's positive-up mouse axis convention.
    pub fn mouse(&mut self, dx: i32, dy: i32) {
        match &mut self.routing {
            FPlayerRouting::Enhanced { input, .. } => {
                input.input_key("Mouse2D", [f64::from(dx), -f64::from(dy), 0.]);
            }
            FPlayerRouting::Native(p) => p.input.mouse_delta(dx as f32, -(dy as f32)),
            FPlayerRouting::Legacy(p) => p.input.mouse_delta(dx as f32, -(dy as f32)),
        }
    }

    /// Drop stale input and elapsed time when the game window loses focus.
    pub fn blur(&mut self) {
        let point = self.cursor.take();
        match &mut self.routing {
            FPlayerRouting::Native(p) => p.blur(point),
            FPlayerRouting::Enhanced { input, .. } => input.flush_pressed_keys(),
            FPlayerRouting::Legacy(p) => p.input.flush_pressed_keys(),
        }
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
        let delta = dt as f32;
        self.character.pawn.control_rotation = self.rotation;
        let (s, c) = self.character.yaw.to_radians().sin_cos();
        self.character.pawn.forward = [c, s, 0.];
        self.character.pawn.right = [-s, c, 0.];
        match &mut self.routing {
            FPlayerRouting::Native(p) => {
                p.controller.location = self.movement.position;
                self.callbacks = p
                    .tick(world, self.projection.as_ref(), self.cursor, delta)
                    .map_err(|e| format!("Pointer frame: {e}"))?;
                self.effects
                    .tick_level(self.content, &p.level, dt)
                    .map_err(|e| format!("Controller effects: {e}"))?;
                if let Some(view) = p.level.target_view() {
                    return Ok(view);
                }
            }
            FPlayerRouting::Enhanced { controller, input } => {
                let native = controller.player();
                native.location = self.movement.position;
                native.systems.clear();
                native.cursor_hit = self
                    .cursor
                    .zip(self.projection.as_ref())
                    .and_then(|(point, view)| view.cursor_hit(world, point, 100000.));
                if let Some(mappings) = controller
                    .tick(delta)
                    .map_err(|e| format!("Local controller tick: {e}"))?
                {
                    input.rebuild_control_mappings(mappings);
                }
                let mut resumed = 0;
                for component in &mut self.components {
                    resumed += component
                        .tick_latent(&mut self.character, delta)
                        .map_err(|e| format!("Possessed pawn tick: {e}"))?;
                }
                self.callbacks = resumed
                    + input
                        .evaluate(dt as f32, |action, instance| {
                            let native = controller.player();
                            std::mem::swap(&mut native.pawn, &mut self.character.pawn);
                            let result = controller.dispatch(action, instance);
                            std::mem::swap(&mut controller.player().pawn, &mut self.character.pawn);
                            let mut count = result.map_err(|e| format!("Input {action}: {e}"))?;
                            for component in &mut self.components {
                                count += component
                                    .dispatch(&mut self.character, action, instance)
                                    .map_err(|e| format!("Dispatch pawn action {action}: {e}"))?;
                            }
                            Ok(count)
                        })
                        .map_err(|e| format!("Player tick: {e}"))?;
                use ue_engine::pawn::controller::ENavigationRequest;
                for command in controller.player().requests.drain(..) {
                    match command {
                        ENavigationRequest::Stop => self.path.abort(),
                        ENavigationRequest::MoveTo(goal) => self
                            .path
                            .request(goal)
                            .map_err(|e| format!("Player path: {e}"))?,
                    }
                }
                self.path
                    .tick(world, &mut self.character.pawn, self.movement, dt);
                self.effects
                    .tick(self.content, &controller.player().systems, dt)
                    .map_err(|e| format!("Player effects: {e}"))?;
            }
            FPlayerRouting::Legacy(p) => {
                p.controller.location = self.movement.position;
                self.callbacks = p
                    .tick(world, &mut self.character, self.movement, delta)
                    .map_err(|e| format!("Player graph: {e}"))?;
                self.effects
                    .tick_level(self.content, p.level(), dt)
                    .map_err(|e| format!("Level effects: {e}"))?;
                if let Some(view) = p.level().controlled_view() {
                    return Ok(view);
                }
            }
        }
        let delta = std::mem::take(&mut self.character.pawn.rotation_input);
        self.rotation = self
            .camera_manager
            .process_view_rotation(self.rotation, delta);
        self.character.pawn.control_rotation = self.rotation;
        if self.character.use_controller_rotation_yaw {
            self.character.yaw = self.rotation[1]
        }
        self.movement.tick_component(world, &mut self.character, dt);
        if let Some(animation) = &mut self.animation {
            animation
                .tick(
                    self.movement.animation_snapshot(&self.character),
                    self.movement.position,
                    world,
                    dt,
                )
                .map_err(|e| format!("Animate possessed character: {e}"))?;
        }
        if let Some(arm) = &mut self.spring_arm {
            let pawn = FTransform {
                rotation: FQuat::from_rotator([0., self.character.yaw, 0.]),
                translation: self.movement.position,
                scale: [1.; 3],
            };
            return arm
                .view(world, pawn, self.rotation, dt)
                .map_err(|e| format!("Follow camera: {e}"));
        }
        if let Some(animation) = &self.animation {
            for mesh in animation.components() {
                if let Some(camera) = mesh.camera() {
                    return camera
                        .view(mesh, self.rotation)
                        .map_err(|e| format!("Local view: {e}"));
                }
            }
        }
        if let FPlayerRouting::Legacy(p) = &self.routing
            && let Some(view) = p.view(self.movement.position, self.character.yaw, self.rotation)
        {
            return Ok(view);
        }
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
