use core_uobject::{
    frame::{FGeneratedClassData, Value},
    property::FPropertyTag,
};
use std::{collections::BTreeMap, path::Path};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FVector},
};
use ue_engine::{
    UWorld,
    blueprint_generated_class::{FLevelScriptBindings, FLevelScriptRuntime},
    input_component::UInputComponent,
    input_settings::UInputSettings,
    player_input::UPlayerInput,
};
use ue_engine::{
    character::ACharacter, character_movement::UCharacterMovementComponent,
    local_light::ULocalLightComponent, pawn::APlayerController, timeline::FTimeline,
    timer_manager::FTimerManager,
};
use umg::{UUserWidget, UWidgetBlueprintGeneratedClass};

#[path = "LaunchPlayerScript.rs"]
mod script;

pub(super) struct FPlayerInputAssets {
    classes: Vec<FGeneratedClassData>,
    settings: UInputSettings,
    ui: ue_engine::user_interface_settings::UUserInterfaceSettings,
    widgets: BTreeMap<i32, UWidgetBlueprintGeneratedClass>,
    level: FLevelScriptBindings,
    lights: Vec<ULocalLightComponent>,
}

pub(super) struct FPlayerInputSession<'a> {
    pub controller: APlayerController,
    pub input: UPlayerInput,
    enhanced: enhanced_input::FEnhancedActorInput,
    ui: &'a ue_engine::user_interface_settings::UUserInterfaceSettings,
    component: UInputComponent<'a>,
    state: FPlayerScriptState<'a>,
    begun: bool,
    initial: Vec<ULocalLightComponent>,
}

struct FPlayerScriptState<'a> {
    class: &'a FGeneratedClassData,
    level: FLevelScriptRuntime<'a>,
    properties: BTreeMap<String, Value>,
    widgets: &'a BTreeMap<i32, UWidgetBlueprintGeneratedClass>,
    active: BTreeMap<i32, UUserWidget<'a>>,
    timelines: BTreeMap<i32, FTimeline>,
    timers: FTimerManager,
    camera: Option<(i32, ue_engine::camera_component::UCameraComponent)>,
    mesh_offset: FVector,
    noise: Vec<(FVector, f32, f32)>,
}

impl FPlayerInputAssets {
    /// Bind legacy project settings, generated widget imports and map-local interactive actors.
    pub fn load(
        content: &Path,
        world: &UWorld,
        classes: Vec<FGeneratedClassData>,
    ) -> Result<Self, String> {
        let settings =
            UInputSettings::project(content).map_err(|e| format!("Legacy input settings: {e}"))?;
        let partition = world.partition.as_ref().ok_or("Missing input world")?;
        let path = world.map_package.as_deref().ok_or("Missing map name")?;
        let file = ue_core::paths::FPaths::game_asset(content, path)
            .map_err(|e| format!("Interaction map: {e}"))?
            .with_extension("umap");
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let level = FLevelScriptBindings::for_interaction(content, &bytes, partition)
            .map_err(|e| format!("Input links: {e}"))?;
        let class = classes.last().ok_or("Missing controlled class")?;
        let mut widgets = BTreeMap::new();
        for (row, item) in class.package.imports.iter().enumerate() {
            if item.class_name == "WidgetBlueprintGeneratedClass" {
                let id = -(row as i32) - 1;
                let widget = UWidgetBlueprintGeneratedClass::load(content, &class.package, id)
                    .map_err(|e| format!("Widget {}: {e}", item.name))?;
                widgets.insert(id, widget);
            }
        }
        Ok(Self {
            classes,
            settings,
            ui: ue_engine::user_interface_settings::UUserInterfaceSettings::load(content)
                .map_err(|e| format!("Player display: {e}"))?,
            level,
            lights: partition.local_lights.clone(),
            widgets,
        })
    }

    /// Construct the controlled actor with independent event storage and input state.
    pub fn bind(&mut self) -> Result<FPlayerInputSession<'_>, String> {
        let class = self.classes.last().ok_or("Missing player class")?;
        let component =
            UInputComponent::bind(&self.classes).map_err(|e| format!("Player input graph: {e}"))?;
        let mut properties = BTreeMap::new();
        for layer in &self.classes {
            properties.extend(
                layer
                    .defaults_for(&class.package)
                    .map_err(|e| format!("Player defaults: {e}"))?,
            );
        }
        let initial = self.lights.clone();
        let mut level = self
            .level
            .instantiate(&mut self.lights)
            .map_err(|e| format!("Level scripts: {e}"))?;
        let name = class
            .package
            .object(class.owner)
            .map_err(|e| format!("Player identity: {e}"))?;
        level.bind_default_character(name);
        let mut state = FPlayerScriptState {
            class,
            level,
            properties,
            widgets: &self.widgets,
            active: BTreeMap::new(),
            timelines: BTreeMap::new(),
            timers: FTimerManager::default(),
            camera: None,
            mesh_offset: [0.; 3],
            noise: Vec::new(),
        };
        state
            .components()
            .map_err(|e| format!("Character construction: {e}"))?;
        Ok(FPlayerInputSession {
            controller: Default::default(),
            state,
            enhanced: Default::default(),
            input: UPlayerInput::new(self.settings.clone()),
            ui: &self.ui,
            component,
            initial,
            begun: false,
        })
    }
}

impl FPlayerScriptState<'_> {
    /// Resolve camera variables, mesh offsets and timeline templates from the generated pawn.
    fn components(&mut self) -> Result<(), String> {
        let package = &self.class.package;
        for (slot, item) in package.exports.iter().enumerate() {
            let kind = package
                .object(item.class)
                .map_err(|e| format!("Character component: {e}"))?;
            if !matches!(
                kind,
                "CameraComponent" | "SCS_Node" | "TimelineTemplate" | "SkeletalMeshComponent"
            ) {
                continue;
            }
            let fields = FPropertyTag::read(&self.class.bytes, package, item)
                .map_err(|e| format!("Component {}: {e}", item.name))?;
            let id = slot as i32 + 1;
            if kind == "SCS_Node" {
                let Some(template) = fields.iter().find(|t| t.name == "ComponentTemplate") else {
                    continue;
                };
                let Some(name) = fields.iter().find(|t| t.name == "InternalVariableName") else {
                    continue;
                };
                let key = package
                    .names
                    .resolve(&mut FArchive::new(name.data))
                    .map_err(|e| format!("Component variable: {e}"))?;
                let index = template
                    .object_index()
                    .map_err(|e| format!("Component {key}: {e}"))?;
                self.properties.insert(key, Value::Object(index));
            } else if kind == "TimelineTemplate" {
                let (key, timeline) = FTimeline::template(self.class, &fields)
                    .map_err(|e| format!("Template {}: {e}", item.name))?;
                self.timelines.insert(id, timeline);
                self.properties.insert(key, Value::Object(id));
            } else {
                if kind == "CameraComponent" {
                    if let Some(camera) =
                        ue_engine::camera_component::UCameraComponent::read(package, None, &fields)
                            .map_err(|e| format!("Pawn camera {}: {e}", item.name))?
                    {
                        self.camera = Some((id, camera));
                    }
                } else if self.properties.get("Mesh") == Some(&Value::Object(id))
                    && let Some(field) = fields.iter().find(|f| f.name == "RelativeLocation")
                {
                    self.mesh_offset = FArchive::new(field.data)
                        .doubles::<3>()
                        .map_err(|e| format!("Mesh offset {}: {e}", item.name))?;
                }
            }
        }
        Ok(())
    }
}

impl FPlayerInputSession<'_> {
    /// Expose component poses and Niagara requests after Blueprint ticks.
    pub fn level(&self) -> &FLevelScriptRuntime<'_> {
        &self.state.level
    }

    /// Return the active camera instance after script updates.
    pub fn camera(&self) -> Option<&ue_engine::camera_component::UCameraComponent> {
        self.state
            .level
            .controlled_camera()
            .or_else(|| self.state.camera.as_ref().map(|(_, camera)| camera))
    }

    /// Compose the camera with its pawn's live world pose.
    pub fn view(
        &self,
        position: FVector,
        yaw: f64,
        control: FVector,
    ) -> Option<ue_engine::FLevelViewportInfo> {
        if let Some(view) = self.state.level.controlled_view() {
            return Some(view);
        }
        let pose = ue_core::transform::FTransform {
            translation: position,
            rotation: FQuat::from_rotator([0., yaw, 0.]),
            scale: [1.; 3],
        };
        Some(self.camera()?.attached_view(pose, control))
    }

    /// Resolve the last view command issued by an active level Blueprint.
    pub fn view_mode(&self) -> Option<ue_engine::EViewModeIndex> {
        self.state.level.view_mode()
    }

    /// Publish live component state into the game render scene.
    pub fn publish(&self, world: &mut UWorld) -> Result<(), String> {
        self.state
            .level
            .publish(world)
            .map(|_| ())
            .map_err(|e| format!("Game scene changes: {e}"))
    }

    /// Discard transient material and light edits on leaving play.
    pub fn restore(&mut self, world: &mut UWorld) -> Result<(), String> {
        self.enhanced = Default::default();
        self.state
            .level
            .reset_components(&self.initial)
            .map_err(|e| format!("Reset scripts: {e}"))?;
        self.publish(world)
            .map_err(|e| format!("Restore scene: {e}"))
    }

    /// Paint attached player widgets in viewport stacking order.
    pub fn paint(
        &self,
        list: &mut slate_core::FSlateWindowElementList,
        bounds: slate_core::Rect,
    ) -> Result<(), String> {
        let scale = self.ui.dpi_scale(bounds.width(), bounds.height());
        let mut layers: Vec<_> = self
            .state
            .active
            .values()
            .filter_map(|w| w.z_order().map(|order| (order, w)))
            .collect();
        layers.sort_by_key(|(order, _)| *order);
        for (order, widget) in layers {
            widget
                .paint(list, bounds, scale)
                .map_err(|e| format!("Player layer {order}: {e}"))?;
        }
        self.paint_messages(list, bounds);
        Ok(())
    }

    /// Lay out priority debug strings using the editor game viewport's small font and canvas spacing.
    fn paint_messages(
        &self,
        list: &mut slate_core::FSlateWindowElementList,
        bounds: slate_core::Rect,
    ) {
        use slate_core::{
            Point,
            font::{FSlateFontInfo, FSlateFontRenderer},
        };
        let messages = self.state.level.screen_messages();
        if messages.is_empty() {
            return;
        }
        let previous = list.clip;
        let mut clip = previous;
        clip.clip(bounds);
        list.set_clip(clip);
        let font = FSlateFontInfo::SMALL;
        let x = bounds.min.x + 40;
        let mut top = bounds.min.y + 45;
        for message in messages.iter().rev() {
            let color = u32::from_le_bytes(ue_core::color::FLinearColor(message.color).to_bgra());
            for line in message.text.lines() {
                if top >= bounds.max.y {
                    break;
                }
                let pixels = i32::from(font.pixels());
                let (_, height, baseline) =
                    FSlateFontRenderer::measure(line, font).unwrap_or((0, pixels, pixels));
                let y = top + baseline;
                list.styled_text(Point { x: x + 1, y: y + 1 }, line, font, 0xff000000);
                list.styled_text(Point { x, y }, line, font, color);
                top += (height as f32 * 1.15) as i32;
            }
        }
        list.set_clip(previous);
    }

    /// Read a bound text block from the active widget tree.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.state
            .active
            .values()
            .find_map(|widget| widget.visible_text(name))
    }

    /// Run startup, input, timer and timeline callbacks against the possessed pawn.
    pub fn tick(
        &mut self,
        world: &UWorld,
        character: &mut ACharacter,
        movement: &mut UCharacterMovementComponent,
        dt: f32,
    ) -> Result<usize, String> {
        let view = self.view(
            movement.position,
            character.yaw,
            character.pawn.control_rotation,
        );
        let camera = view.map_or(movement.position, |pose| pose.cam_position.map(f64::from));
        let camera_rotation = view.map_or(character.pawn.control_rotation, |pose| {
            pose.cam_rotation.map(f64::from)
        });
        let fov = self.camera().map_or(90., |c| c.field_of_view);
        self.state.noise.clear();
        self.input
            .process_input(dt, fov)
            .map_err(|e| format!("Legacy axes: {e}"))?;
        let mut receiver = script::FPlayerReceiver {
            world,
            state: &mut self.state,
            character,
            movement,
            camera,
            camera_rotation,
            scaled: self.input.settings.legacy_scales,
        };
        if !self.begun {
            receiver
                .state
                .level
                .begin_play()
                .map_err(|e| format!("Begin level play: {e}"))?;
            if self.component.implements("ReceiveBeginPlay") {
                self.component
                    .event("ReceiveBeginPlay", &[], &mut receiver)
                    .map_err(|e| format!("Pawn BeginPlay: {e}"))?;
            }
            self.begun = true;
        }
        receiver
            .state
            .level
            .set_frame_delta(dt)
            .map_err(|e| format!("Input time: {e}"))?;
        let enhanced = self
            .enhanced
            .tick(world, &mut receiver.state.level, &self.input, dt)
            .map_err(|e| format!("Enhanced actor input: {e}"))?;
        let actor_calls = enhanced
            + receiver
                .state
                .level
                .process_input(&mut self.input, false)
                .map_err(|e| format!("Level input: {e}"))?;
        receiver
            .state
            .level
            .update_default_player(receiver.character, receiver.movement);
        let count = actor_calls
            + if receiver.state.level.controlled_character().is_some() {
                0
            } else {
                self.component
                    .dispatch(&mut self.input, false, &mut receiver)
                    .map_err(|e| format!("Pawn input: {e}"))?
            };
        if self.component.implements("ReceiveTick") {
            self.component
                .event("ReceiveTick", &[Value::Float(dt)], &mut receiver)
                .map_err(|e| format!("Pawn Tick: {e}"))?;
        }
        receiver
            .state
            .level
            .update_overlaps(
                0,
                receiver.movement.position,
                receiver.movement.radius,
                receiver.movement.half_height,
            )
            .map_err(|e| format!("Character overlaps: {e}"))?;
        let mut callbacks = Vec::new();
        for timeline in receiver.state.timelines.values_mut() {
            timeline
                .tick(dt, &mut receiver.state.properties, &mut callbacks)
                .map_err(|e| format!("Player timeline: {e}"))?;
        }
        for (binding, args) in callbacks {
            self.component
                .event(&binding.method, &args, &mut receiver)
                .map_err(|e| format!("Player timeline event: {e}"))?;
        }
        for event in receiver
            .state
            .timers
            .tick(dt.into())
            .map_err(|e| format!("Player timer: {e}"))?
        {
            self.component
                .event(&event, &[], &mut receiver)
                .map_err(|e| format!("Timed event {event}: {e}"))?;
        }
        receiver
            .state
            .level
            .tick_world(world, dt)
            .map_err(|e| format!("Level timelines: {e}"))?;
        let damage = receiver.state.level.take_pawn_damage();
        if self.component.implements("ReceiveAnyDamage") {
            for event in damage {
                self.component
                    .event("ReceiveAnyDamage", &event, &mut receiver)
                    .map_err(|e| format!("Player damage event: {e}"))?;
            }
        }
        Ok(count)
    }
}
