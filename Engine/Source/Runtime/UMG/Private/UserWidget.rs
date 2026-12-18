use core_uobject::frame::{FPersistentUberGraphFrame, FScriptClass, ScriptObject, Value};
use std::collections::BTreeMap;

#[path = "WidgetBlueprintGeneratedClass.rs"]
mod generated;
#[path = "Components/Image.rs"]
mod image;
#[path = "Components/CanvasPanel.rs"]
mod panel;
#[path = "Components/TextBlock.rs"]
mod text_block;
#[path = "Components/Widget.rs"]
mod widget;
#[path = "Components/WidgetComponent.rs"]
mod widget_component;
pub use generated::UWidgetBlueprintGeneratedClass;
pub use widget_component::{EWidgetBlendMode, EWidgetGeometryMode, EWidgetSpace};
pub use widget_component::{EWidgetTimingPolicy, EWindowVisibility, UWidgetComponent};

struct FWidgetTree<'a> {
    variables: &'a BTreeMap<String, i32>,
    text: BTreeMap<i32, String>,
}

pub struct UUserWidget<'a> {
    class: FScriptClass<'a>,
    frame: FPersistentUberGraphFrame,
    tree: FWidgetTree<'a>,
    z_order: Option<i32>,
    root: &'a panel::UCanvasPanel,
}

impl<'a> UUserWidget<'a> {
    /// Allocate per-player widget variables and a private event graph frame.
    pub fn create(class: &'a UWidgetBlueprintGeneratedClass) -> Result<Self, String> {
        let data = &class.data;
        let functions = FScriptClass::load(&data.package, &data.bytes, data.owner)
            .map_err(|e| format!("Link widget {}: {e}", data.package_name))?;
        Ok(Self {
            root: &class.root,
            class: functions,
            frame: Default::default(),
            tree: FWidgetTree {
                variables: &class.variables,
                text: class.text.clone(),
            },
            z_order: None,
        })
    }

    /// Dispatch viewport calls and generated widget functions.
    pub fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &*args) {
            ("AddToViewport", [Value::Int(order)]) => {
                self.z_order = Some(*order);
                Ok(Value::Void)
            }
            ("RemoveFromParent", []) => {
                self.z_order = None;
                Ok(Value::Void)
            }
            ("IsInViewport", []) => Ok(Value::Bool(self.z_order.is_some())),
            _ => self
                .class
                .process_event_mut(name, args, &mut self.tree, &mut self.frame)
                .map_err(|e| format!("Widget {name}: {e}")),
        }
    }

    /// Query the game viewport layer assigned by AddToViewport.
    pub fn z_order(&self) -> Option<i32> {
        self.z_order
    }

    /// Keep each game layer clipped to the target player viewport.
    pub fn paint(
        &self,
        list: &mut slate_core::FSlateWindowElementList,
        bounds: slate_core::Rect,
        scale: f32,
    ) -> Result<(), String> {
        if self.z_order.is_none() || bounds.width() <= 0 || bounds.height() <= 0 {
            return Ok(());
        }
        let saved = list.clip;
        let mut region = bounds;
        region.clip(saved);
        list.set_clip(region);
        let result = self.root.paint(bounds, scale, &self.tree.text, list);
        list.clip = saved;
        result.map_err(|e| format!("Widget tree paint: {e}"))
    }

    /// Resolve a visible TextBlock in the current viewport.
    pub fn visible_text(&self, name: &str) -> Option<&str> {
        self.z_order?;
        self.tree
            .text
            .get(self.tree.variables.get(name)?)
            .map(String::as_str)
    }
}

impl ScriptObject for FWidgetTree<'_> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[];

    /// Resolve a generated variable to its widget export.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.variables
            .get(name)
            .copied()
            .map(Value::Object)
            .ok_or_else(|| format!("Unknown widget {name}"))
    }

    /// Preserve FText display strings when a script calls UTextBlock::SetText.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let Value::Object(id) = target else {
            return Err(format!("Invalid widget target {target:?}"));
        };
        let text = self
            .text
            .get_mut(id)
            .ok_or_else(|| format!("Not a text block: {id}"))?;
        match (name, args) {
            ("SetText", [Value::String(value)]) => {
                text.clone_from(value);
                Ok(Value::Void)
            }
            ("GetText", []) => Ok(Value::String(text.clone())),
            _ => Err(format!("Unsupported text block call {name}")),
        }
    }

    /// Report unregistered native widget functions to the calling frame.
    fn invoke(&mut self, name: &str, _args: &mut [Value]) -> Result<Value, String> {
        Err(format!("Unbound widget method {name}"))
    }
}
