use core_uobject::frame::FGeneratedClassData;
use std::path::Path;
use ue_core::FIntPoint;
use ue_engine::local_light::ULocalLightComponent;
use ue_engine::{
    FSceneView, UWorld,
    blueprint_generated_class::{FLevelScriptBindings, FLevelScriptRuntime},
    pawn::APlayerController,
};

pub(super) struct FControllerAssets {
    bindings: FLevelScriptBindings,
    lights: Vec<ULocalLightComponent>,
}

pub(super) struct FControllerSession<'a> {
    pub controller: APlayerController,
    pub level: FLevelScriptRuntime<'a>,
    initial: Vec<ULocalLightComponent>,
    events: Vec<(Option<FIntPoint>, bool)>,
    pressed: bool,
    begun: bool,
}

impl FControllerAssets {
    /// Link map-side delegates independently of player pawn input bindings.
    pub fn load(content: &Path, world: &UWorld) -> Result<Self, String> {
        let partition = world
            .partition
            .as_ref()
            .ok_or("Player requires a persistent partition")?;
        let name = world.map_package.as_deref().ok_or("Missing player map")?;
        let file = ue_core::paths::FPaths::game_asset(content, name)
            .map_err(|e| format!("Controller map: {e}"))?
            .with_extension("umap");
        let bytes = std::fs::read(&file)
            .map_err(|e| format!("Read controller map {}: {e}", file.display()))?;
        let bindings = FLevelScriptBindings::for_interaction(content, &bytes, partition)
            .map_err(|e| format!("Link controller level: {e}"))?;
        Ok(Self {
            bindings,
            lights: partition.local_lights.clone(),
        })
    }

    /// Bind the placed graph to native input using the selected controller class defaults.
    pub fn bind(
        &mut self,
        classes: &[FGeneratedClassData],
    ) -> Result<FControllerSession<'_>, String> {
        let initial = self.lights.clone();
        let mut level = self
            .bindings
            .instantiate(&mut self.lights)
            .map_err(|e| format!("Create controller world: {e}"))?;
        level.bind_default_character("DefaultPawn");
        level
            .bind_pointer(classes)
            .map_err(|e| format!("Bind click events: {e}"))?;
        Ok(FControllerSession {
            controller: Default::default(),
            level,
            initial,
            events: Vec::new(),
            begun: false,
            pressed: false,
        })
    }
}

impl FControllerSession<'_> {
    /// Preserve pointer positions for all button transitions between successive game frames.
    pub fn button(&mut self, point: Option<FIntPoint>, pressed: bool) {
        if self.pressed != pressed {
            self.events.push((point, pressed));
            self.pressed = pressed;
        }
    }

    /// Release the held button at its last location before clearing the hover target.
    pub fn blur(&mut self, point: Option<FIntPoint>) {
        if self.pressed {
            self.button(point, false)
        }
    }

    /// Deproject the last rendered viewport, apply button edges, then evaluate drag graphs.
    pub fn tick(
        &mut self,
        world: &UWorld,
        view: Option<&FSceneView>,
        point: Option<FIntPoint>,
        dt: f32,
    ) -> Result<usize, String> {
        if !self.begun {
            self.level
                .begin_play()
                .map_err(|e| format!("Controller BeginPlay: {e}"))?;
            self.begun = true;
        }
        let segment =
            |p: Option<FIntPoint>| p.zip(view).and_then(|(p, v)| v.pointer_segment(p, 100000.));
        let mut dispatched = 0;
        let mut last = None;
        for (at, pressed) in self.events.drain(..) {
            if last != Some(at) {
                self.level
                    .update_pointer(world, segment(at))
                    .map_err(|e| format!("Button hit: {e}"))?;
                last = Some(at);
            }
            if self
                .level
                .pointer_button("LeftMouseButton", pressed)
                .map_err(|e| format!("Mouse edge: {e}"))?
            {
                dispatched += 1
            }
        }
        if last != Some(point) {
            self.level
                .update_pointer(world, segment(point))
                .map_err(|e| format!("Cursor query: {e}"))?;
        }
        self.controller.cursor_hit = self.level.pointer_hit().map(|h| h.result);
        self.level
            .tick(dt)
            .map_err(|e| format!("Controller Tick: {e}"))?;
        Ok(dispatched)
    }

    /// Restore all modified scene primitives and release queued input on EndPlay.
    pub fn restore(&mut self, world: &mut UWorld) -> Result<(), String> {
        self.level
            .reset_components(&self.initial)
            .map_err(|e| format!("Reset controller: {e}"))?;
        self.controller.cursor_hit = None;
        self.events.clear();
        self.pressed = false;
        self.begun = false;
        self.level
            .publish(world)
            .map(|_| ())
            .map_err(|e| format!("Restore controller scene: {e}"))
    }
}
