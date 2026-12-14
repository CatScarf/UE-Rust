use crate::input_settings::FInputChord;
use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EInputEvent {
    Pressed,
    Released,
    Repeat,
    DoubleClick,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FInputBinding {
    Axis(String),
    Action(String, EInputEvent),
    Key(FInputChord, EInputEvent),
}

#[derive(Clone, Debug)]
pub struct FBlueprintInputDelegateBinding {
    pub input: FInputBinding,
    pub function: String,
    pub consume: bool,
    pub paused: bool,
    pub override_parent: bool,
}

/// Locate a required field in an input binding struct.
fn field<'a, 'b>(
    fields: &'a [FPropertyTag<'b>],
    name: &str,
) -> Result<&'a FPropertyTag<'b>, String> {
    fields
        .iter()
        .find(|tag| tag.name == name)
        .ok_or_else(|| format!("Missing input field {name}"))
}

/// Resolve function and action names including FName numeric suffixes.
fn name(package: &FPackage, tags: &[FPropertyTag<'_>], key: &str) -> Result<String, String> {
    let tag = field(tags, key).map_err(|e| format!("Read name: {e}"))?;
    package
        .names
        .resolve(&mut FArchive::new(tag.data))
        .map_err(|e| format!("Resolve {key}: {e}"))
}

/// Read a bit override or keep the declared struct default.
fn bit(tags: &[FPropertyTag<'_>], key: &str, default: bool) -> bool {
    tags.iter()
        .find(|tag| tag.name == key)
        .map_or(default, |tag| tag.flags & 16 != 0)
}

/// Open an embedded FInputChord or FKey.
fn nested<'b>(
    package: &FPackage,
    tags: &[FPropertyTag<'b>],
    key: &str,
) -> Result<Vec<FPropertyTag<'b>>, String> {
    let tag = field(tags, key).map_err(|e| format!("Input struct: {e}"))?;
    FPropertyTag::fields(
        &mut FArchive::new(tag.data),
        &package.names,
        package.summary.property_version(),
    )
    .map_err(|e| format!("Input struct {key}: {e}"))
}

impl FBlueprintInputDelegateBinding {
    /// Resolve a key edge from the Blueprint's serialized EInputEvent.
    fn event(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<EInputEvent, String> {
        if !tags.iter().any(|tag| tag.name == "InputKeyEvent") {
            return Ok(EInputEvent::Pressed);
        }
        let raw = name(package, tags, "InputKeyEvent").map_err(|e| format!("Input event: {e}"))?;
        match raw.as_str() {
            "IE_Pressed" => Ok(EInputEvent::Pressed),
            "IE_Released" => Ok(EInputEvent::Released),
            "IE_Repeat" => Ok(EInputEvent::Repeat),
            "IE_DoubleClick" => Ok(EInputEvent::DoubleClick),
            _ => Err(format!("Unsupported input edge {raw}")),
        }
    }

    /// Decode the key plus modifier requirements of an explicit key event.
    fn chord(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<FInputChord, String> {
        let chord = nested(package, tags, "InputChord").map_err(|e| format!("Input chord: {e}"))?;
        let key = nested(package, &chord, "Key").map_err(|e| format!("Chord key: {e}"))?;
        Ok(FInputChord {
            key: name(package, &key, "KeyName").map_err(|e| format!("Keyboard name: {e}"))?,
            ctrl: bit(&chord, "bCtrl", false),
            alt: bit(&chord, "bAlt", false),
            shift: bit(&chord, "bShift", false),
            cmd: bit(&chord, "bCmd", false),
        })
    }

    /// Decode one generated input binding with its inherited policy flags.
    fn read(package: &FPackage, kind: &str, row: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let function = name(package, row, "FunctionNameToBind")
            .map_err(|e| format!("Delegate target: {e}"))?;
        let input = match kind {
            "InputAxisDelegateBinding" => FInputBinding::Axis(
                name(package, row, "InputAxisName")
                    .map_err(|e| format!("Axis: {e}"))?
                    .to_ascii_lowercase(),
            ),
            "InputActionDelegateBinding" => FInputBinding::Action(
                name(package, row, "InputActionName")
                    .map_err(|e| format!("Action: {e}"))?
                    .to_ascii_lowercase(),
                Self::event(package, row).map_err(|e| format!("Action event: {e}"))?,
            ),
            "InputKeyDelegateBinding" => FInputBinding::Key(
                Self::chord(package, row).map_err(|e| format!("Key: {e}"))?,
                Self::event(package, row).map_err(|e| format!("Key event: {e}"))?,
            ),
            _ => return Err(format!("Unknown input binding {kind}")),
        };
        Ok(Self {
            input,
            function,
            consume: bit(row, "bConsumeInput", true),
            paused: bit(row, "bExecuteWhenPaused", false),
            override_parent: bit(row, "bOverrideParentBinding", true),
        })
    }

    /// Load generated delegate arrays owned by this class, preserving sibling bindings.
    pub fn load(layer: &FGeneratedClassData) -> Result<Vec<Self>, String> {
        let package = &layer.package;
        let mut delegates = Vec::new();
        for export in package
            .exports
            .iter()
            .filter(|item| item.outer == layer.owner)
        {
            let kind = package
                .object(export.class)
                .map_err(|e| format!("Input object class: {e}"))?;
            if !matches!(
                kind,
                "InputAxisDelegateBinding"
                    | "InputActionDelegateBinding"
                    | "InputKeyDelegateBinding"
            ) {
                continue;
            }
            let tags = FPropertyTag::read(&layer.bytes, package, export)
                .map_err(|e| format!("Input {kind}: {e}"))?;
            let key = format!("{kind}s");
            let Some(array) = tags.iter().find(|tag| tag.name == key) else {
                continue;
            };
            let rows = array
                .structures(
                    &package.names,
                    package.summary.property_version(),
                    &format!("Blueprint{kind}"),
                )
                .map_err(|e| format!("Bindings {key}: {e}"))?;
            for row in rows {
                delegates.push(
                    Self::read(package, kind, &row).map_err(|e| format!("Read {kind}: {e}"))?,
                );
            }
        }
        Ok(delegates)
    }
}
