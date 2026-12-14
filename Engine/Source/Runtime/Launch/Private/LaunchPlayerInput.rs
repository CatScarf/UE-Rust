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
    camera: Option<(i32, FVector)>,
    mesh_offset: FVector,
    fov: f32,
    blend_weight: f32,
    noise: Vec<(FVector, f32, f32)>,
}

impl FPlayerInputAssets {
    /// Bind legacy project settings, generated widget imports and map-local interactive actors.
    pub fn load(
        content: &Path,
        world: &UWorld,
        classes: Vec<FGeneratedClassData>,
    ) -> Result<Self, String> {
        let ini = content
            .parent()
            .ok_or("Missing project directory")?
            .join("Config/DefaultInput.ini");
        let config = ue_core::config::FConfigFile::read(&ini)
            .map_err(|e| format!("Input configuration: {e}"))?;
        let settings =
            UInputSettings::read(&config).map_err(|e| format!("Project mappings: {e}"))?;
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
        let level = self
            .level
            .instantiate(&mut self.lights)
            .map_err(|e| format!("Level scripts: {e}"))?;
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
            fov: 90.,
            blend_weight: 1.,
            noise: Vec::new(),
        };
        state
            .components()
            .map_err(|e| format!("Character construction: {e}"))?;
        Ok(FPlayerInputSession {
            controller: Default::default(),
            state,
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
                let mut offset = [0.; 3];
                for field in &fields {
                    if field.name == "RelativeLocation" {
                        offset = FArchive::new(field.data)
                            .doubles::<3>()
                            .map_err(|e| format!("Offset {}: {e}", item.name))?
                    }
                    if kind == "CameraComponent" && field.name == "FieldOfView" {
                        self.fov = f32::from_le_bytes(
                            field
                                .data
                                .try_into()
                                .map_err(|e| format!("Camera FOV: {e}"))?,
                        )
                    }
                }
                if kind == "CameraComponent" {
                    self.camera = Some((id, offset))
                } else if self.properties.get("Mesh") == Some(&Value::Object(id)) {
                    self.mesh_offset = offset
                }
            }
        }
        Ok(())
    }
}

impl FPlayerInputSession<'_> {
    /// Use the authored camera relative to the pawn's facing direction.
    pub fn origin(&self, position: FVector, yaw: f64) -> Option<FVector> {
        let (_, offset) = self.state.camera?;
        let offset = FQuat::from_rotator([0., yaw, 0.]).rotate(offset);
        Some(std::array::from_fn(|i| position[i] + offset[i]))
    }

    /// Read the FOV after timeline-driven changes.
    pub fn fov(&self) -> f32 {
        self.state.fov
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
        Ok(())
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
        let camera = self
            .origin(movement.position, character.yaw)
            .unwrap_or(movement.position);
        self.state.noise.clear();
        self.input
            .process_input(dt, self.state.fov)
            .map_err(|e| format!("Legacy axes: {e}"))?;
        let mut receiver = script::FPlayerReceiver {
            world,
            state: &mut self.state,
            character,
            movement,
            camera,
            scaled: self.input.settings.legacy_scales,
        };
        if !self.begun {
            if self.component.implements("ReceiveBeginPlay") {
                self.component
                    .event("ReceiveBeginPlay", &[], &mut receiver)
                    .map_err(|e| format!("Pawn BeginPlay: {e}"))?;
            }
            self.begun = true;
        }
        let count = self
            .component
            .dispatch(&mut self.input, false, &mut receiver)
            .map_err(|e| format!("Pawn input: {e}"))?;
        if self.component.implements("ReceiveTick") {
            self.component
                .event("ReceiveTick", &[Value::Float(dt)], &mut receiver)
                .map_err(|e| format!("Pawn Tick: {e}"))?;
        }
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
            .tick(dt)
            .map_err(|e| format!("Level timelines: {e}"))?;
        Ok(count)
    }
}
