#[path = "SMaterialEditorViewport.rs"]
mod viewport;
use slate::{FG, HEADER, Icon, MUTED, SCanvas};
use slate_core::Rect;
use ue_engine::{
    material_input::{FMaterialGraph, FMaterialInputs},
    materials::FMaterialParameterValue as Value,
};
use viewport::SMaterialEditorViewport;

#[derive(Clone, Copy, PartialEq)]
pub enum MaterialAction {
    Light(i32),
    Exposure(i32),
    Roughness(i32),
    Metallic(i32),
    Specular(i32),
    Meshes,
    Reset,
    Parameters(bool),
    Layer(usize),
}

pub struct FMaterialInstanceEditor {
    graph: FMaterialGraph,
    viewport: SMaterialEditorViewport,
    inputs: Option<FMaterialInputs>,
    layer: usize,
    meshes: bool,
    parameters: bool,
}

impl FMaterialInstanceEditor {
    /// Bind uniform properties alongside an optional per-pixel color program.
    fn inputs(graph: &FMaterialGraph) -> Option<FMaterialInputs> {
        graph.surface.as_ref().ok().map(|r| r.inputs)
    }

    /// Share the selected graph with the preview and temporary mesh override.
    pub fn program(
        &self,
    ) -> Option<&std::sync::Arc<ue_engine::material_compiler::FMaterialProgram>> {
        self.graph.surface.as_ref().ok()?.program.as_ref()
    }

    /// Start a non-destructive material preview from the resolved native graph.
    pub fn new(graph: FMaterialGraph) -> Self {
        let inputs = Self::inputs(&graph);
        Self {
            graph,
            inputs,
            meshes: false,
            parameters: false,
            layer: 0,
            viewport: Default::default(),
        }
    }

    /// Expose a temporary whole-scene override while the preview switch is active.
    pub fn mesh_override(&self) -> Option<FMaterialInputs> {
        self.inputs.filter(|_| self.meshes)
    }

    /// Return a D3D12 preview only for graphs with supported surface inputs.
    pub fn scene(&self, panel: Rect) -> Option<ue_engine::FMaterialPreview> {
        if self.parameters && panel.height() < 465 {
            return None;
        }
        self.viewport.scene(panel, self.inputs?)
    }

    /// Keep temporary surface overrides and light controls local to this editor.
    pub fn execute(&mut self, action: MaterialAction) {
        match action {
            MaterialAction::Parameters(show) => self.parameters = show,
            MaterialAction::Layer(n) if n < self.graph.instances.len() => self.layer = n,
            MaterialAction::Layer(_) => {}
            MaterialAction::Light(delta) => {
                self.viewport.azimuth =
                    (self.viewport.azimuth + delta.rem_euclid(360)).rem_euclid(360)
            }
            MaterialAction::Exposure(delta) => {
                self.viewport.exposure = self.viewport.exposure.saturating_add(delta).clamp(-16, 16)
            }
            MaterialAction::Roughness(delta) => {
                if let Some(inputs) = &mut self.inputs {
                    inputs.roughness = (inputs.roughness + delta as f32 * 0.05).clamp(0., 1.);
                }
            }
            MaterialAction::Specular(delta) => {
                if let Some(inputs) = &mut self.inputs {
                    inputs.specular = (inputs.specular + delta as f32 * 0.05).clamp(0., 1.);
                }
            }
            MaterialAction::Metallic(delta) => {
                if let Some(inputs) = &mut self.inputs {
                    inputs.metallic = (inputs.metallic + delta as f32 * 0.05).clamp(0., 1.);
                }
            }
            MaterialAction::Meshes => self.meshes = !self.meshes,
            MaterialAction::Reset => {
                self.meshes = false;
                self.inputs = Self::inputs(&self.graph);
                self.viewport = Default::default();
            }
        }
    }

    /// Convert a linear parameter into an sRGB color chip.
    fn swatch(rgb: [f32; 3]) -> u32 {
        rgb.into_iter().fold(0, |packed, v| {
            let v = v.clamp(0., 1.);
            let srgb = if v <= 0.0031308 {
                12.92 * v
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            };
            (packed << 8) | (srgb * 255.).round() as u32
        })
    }

    /// Draw the surface preview and its bound controls inside a docking well.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        panel: Rect,
        command: fn(MaterialAction) -> A,
        source: bool,
    ) {
        let saved = ui.draw.clip;
        ui.draw.set_clip(panel);
        let (x, y, right) = (panel.min.x, panel.min.y, panel.max.x);
        ui.draw.fill(panel, slate::PANEL);
        let label = self
            .graph
            .layers
            .first()
            .and_then(|s| s.rsplit('/').next())
            .unwrap_or("Material");
        ui.icon(x + 21, y + 24, Icon::Light, 0x87d0a1);
        ui.draw.text(x + 39, y + 30, label, 16, 0xefefef);
        let mut top = y + 43;
        let compact = panel.height() < 465;
        if compact && self.inputs.is_some() && SMaterialEditorViewport::bounds(panel).is_some() {
            let center = (x + right) / 2;
            ui.button(
                Rect::new(x + 9, top, center - 1, top + 24),
                "Preview",
                command(MaterialAction::Parameters(false)),
                !self.parameters,
            );
            ui.button(
                Rect::new(center + 1, top, right - 9, top + 24),
                "Parameters",
                command(MaterialAction::Parameters(true)),
                self.parameters,
            );
            top += 30;
            if self.parameters {
                self.properties(ui, panel, top, command);
                ui.draw.set_clip(saved);
                return;
            }
        }
        if let Some(scene) = self.scene(panel) {
            ui.draw.viewport(scene.rect);
            top = scene.rect.max.y + 6;
            let p = scene.inputs;
            ui.draw.fill(Rect::new(x, top, right, top + 27), HEADER);
            if !source || panel.width() >= 335 {
                ui.draw.text(x + 12, top + 19, "Preview", 14, FG);
            }
            if source {
                ui.tool(
                    Rect::new((right - 245).max(x + 4), top, right - 94, top + 26),
                    Icon::Box,
                    "Try on Meshes",
                    command(MaterialAction::Meshes),
                    self.meshes,
                    false,
                );
            }
            ui.tool(
                Rect::new(right - 90, top, right - 6, top + 26),
                Icon::Reset,
                "Reset",
                command(MaterialAction::Reset),
                false,
                false,
            );
            top += 32;
            if let Some(program) = self.program() {
                ui.draw.text(
                    x + 14,
                    top + 17,
                    format!("Base Color    {} instructions", program.instructions.len()),
                    13,
                    FG,
                );
            } else {
                ui.draw.rounded(
                    Rect::new(x + 14, top + 2, x + 35, top + 22),
                    Self::swatch(p.base_color),
                    3,
                );
                ui.draw.text(
                    x + 44,
                    top + 17,
                    format!(
                        "Linear RGB    {:.3}    {:.3}    {:.3}",
                        p.base_color[0], p.base_color[1], p.base_color[2]
                    ),
                    13,
                    FG,
                );
            }
            top += 28;
            let light = self.viewport.azimuth;
            let ev = self.viewport.exposure as f32 * 0.25;
            for (title, value, minus, plus) in [
                (
                    "Light angle",
                    format!("{light}°"),
                    MaterialAction::Light(-15),
                    MaterialAction::Light(15),
                ),
                (
                    "Exposure",
                    format!("{ev:+.2} EV"),
                    MaterialAction::Exposure(-1),
                    MaterialAction::Exposure(1),
                ),
                (
                    "Roughness",
                    format!("{:.3}", p.roughness),
                    MaterialAction::Roughness(-1),
                    MaterialAction::Roughness(1),
                ),
                (
                    "Metallic",
                    format!("{:.3}", p.metallic),
                    MaterialAction::Metallic(-1),
                    MaterialAction::Metallic(1),
                ),
                (
                    "Specular",
                    format!("{:.3}", p.specular),
                    MaterialAction::Specular(-1),
                    MaterialAction::Specular(1),
                ),
            ] {
                ui.draw.text(x + 14, top + 17, title, 13, FG);
                ui.draw.rounded(
                    Rect::new(x + 121, top, right - 10, top + 23),
                    slate::RECESSED,
                    4,
                );
                ui.draw.text(x + 130, top + 17, value, 13, FG);
                ui.button(
                    Rect::new(right - 70, top, right - 41, top + 23),
                    "−",
                    command(minus),
                    false,
                );
                ui.button(
                    Rect::new(right - 40, top, right - 11, top + 23),
                    "+",
                    command(plus),
                    false,
                );
                top += 26;
            }
        } else if self.inputs.is_none()
            && let Err(reason) = &self.graph.surface
        {
            ui.draw
                .text(x + 12, top + 18, "Preview unavailable", 14, 0xefac56);
            let detail = reason.rsplit(": ").next().unwrap_or(reason);
            ui.draw.text(x + 12, top + 40, detail, 13, MUTED);
            top += 50;
        } else {
            ui.draw.text(
                x + 12,
                top + 18,
                "Expand the panel to show the preview.",
                13,
                MUTED,
            );
            top += 30;
        }
        if !compact || self.inputs.is_none() || SMaterialEditorViewport::bounds(panel).is_none() {
            self.properties(ui, panel, top + 2, command);
        }
        ui.draw.set_clip(saved);
    }

    /// Display the values declared by the chosen level of the instance hierarchy.
    fn properties<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        panel: Rect,
        top: i32,
        command: fn(MaterialAction) -> A,
    ) {
        let Some(instance) = self.graph.instances.get(self.layer) else {
            return;
        };
        let (x, right) = (panel.min.x, panel.max.x);
        let name = self.graph.layers[self.layer]
            .rsplit('/')
            .next()
            .unwrap_or_default();
        ui.draw.fill(Rect::new(x, top, right, top + 26), HEADER);
        ui.draw.text(
            x + 12,
            top + 18,
            format!("Overrides    /    {name}"),
            13,
            FG,
        );
        if self.layer > 0 {
            ui.button(
                Rect::new(right - 67, top, right - 37, top + 25),
                "‹",
                command(MaterialAction::Layer(self.layer - 1)),
                false,
            );
        }
        if self.layer + 1 < self.graph.instances.len() {
            ui.button(
                Rect::new(right - 36, top, right - 6, top + 25),
                "›",
                command(MaterialAction::Layer(self.layer + 1)),
                false,
            );
        }
        if let Some(parent) = &instance.parent {
            ui.draw.text(
                x + 14,
                top + 44,
                format!("Parent    {}", parent.rsplit('/').next().unwrap_or(parent)),
                13,
                MUTED,
            );
        }
        for (i, parameter) in instance.parameters.iter().enumerate() {
            let y = top + 52 + i as i32 * 21;
            if y >= panel.max.y {
                break;
            }
            ui.draw.text(x + 14, y + 15, &parameter.info.name, 13, FG);
            let narrow = panel.width() < 365;
            let value = match &parameter.value {
                Value::Scalar(v) => format!("{v:.4}"),
                Value::Vector([r, g, b, a]) => {
                    ui.draw.rounded(
                        Rect::new(x + 167, y + 1, x + 187, y + 19),
                        Self::swatch([*r, *g, *b]),
                        3,
                    );
                    if narrow {
                        format!("#{:06X}", Self::swatch([*r, *g, *b]))
                    } else {
                        format!("{r:.3}  {g:.3}  {b:.3}  {a:.3}")
                    }
                }
                Value::StaticSwitch(v) => {
                    if narrow {
                        v.to_string()
                    } else {
                        format!("Static switch    {v}")
                    }
                }
                Value::StaticComponentMask(mask) => ['R', 'G', 'B', 'A']
                    .into_iter()
                    .zip(mask)
                    .filter_map(|(channel, &selected)| selected.then_some(channel))
                    .collect(),
                Value::TextureExport { object, .. } => object.clone(),
                Value::Texture(path) => path.as_deref().unwrap_or("None").to_owned(),
            };
            ui.draw.text(x + 194, y + 15, value, 13, FG);
        }
    }
}
