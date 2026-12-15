use crate::delegates::name;
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[path = "InputModifierBlueprint.rs"]
mod blueprint;
#[derive(Debug)]
pub enum UInputModifier {
    Blueprint(Box<blueprint::UInputModifierBlueprint>),
    Negate([bool; 3]),
    Scalar([f64; 3]),
    SwizzleAxis([usize; 3]),
    DeadZone {
        lower: f32,
        upper: f32,
        kind: DeadZoneType,
    },
}

#[derive(Debug)]
pub enum DeadZoneType {
    Radial,
    Axial,
    UnscaledRadial,
}

/// Resolve a reflected enum including names written by legacy assets.
pub(crate) fn variant(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<String, String> {
    let value = name(package, tag).map_err(|e| format!("Enum {}: {e}", tag.name))?;
    Ok(value.rsplit("::").next().unwrap_or(&value).to_owned())
}

impl UInputModifier {
    /// Decode the modifier chain in the order stored on the mapping or action.
    pub(crate) fn chain(
        content: &std::path::Path,
        bytes: &[u8],
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
    ) -> Result<Vec<Self>, String> {
        Self::objects(
            bytes,
            package,
            tags,
            "Modifiers",
            |class, package, fields| {
                if class.ends_with("_C") {
                    let graph = blueprint::UInputModifierBlueprint::load(content, package, class)
                        .map_err(|e| format!("Modifier class {class}: {e}"))?;
                    Ok(Self::Blueprint(Box::new(graph)))
                } else {
                    Self::decode(class, package, fields)
                        .map_err(|e| format!("Native modifier {class}: {e}"))
                }
            },
        )
        .map_err(|e| format!("Modifiers: {e}"))
    }

    /// Load instanced subobjects using the owning package's export table.
    pub(crate) fn objects<T>(
        bytes: &[u8],
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
        field: &str,
        decode: impl Fn(&str, &FPackage, &[FPropertyTag<'_>]) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        let mut result = Vec::new();
        for tag in tags.iter().filter(|t| t.name == field) {
            let mut ar = FArchive::new(tag.data);
            let count = ar
                .count(&tag.name)
                .map_err(|e| format!("Input array: {e}"))?;
            if count != (tag.data.len() - 4) / 4 || tag.data.len() % 4 != 0 {
                return Err(format!("Invalid {} list", tag.name));
            }
            for _ in 0..count {
                let index = ar
                    .i32("modifier")
                    .map_err(|e| format!("Input reference: {e}"))?;
                if index == 0 {
                    continue;
                }
                let export = usize::try_from(index)
                    .ok()
                    .and_then(|i| package.exports.get(i - 1))
                    .ok_or_else(|| format!("Expected local input object {index}"))?;
                let class = package
                    .object(export.class)
                    .map_err(|e| format!("Input class {index}: {e}"))?;
                let fields = FPropertyTag::read(bytes, package, export)
                    .map_err(|e| format!("Read {class}: {e}"))?;
                result.push(
                    decode(class, package, &fields).map_err(|e| format!("{}: {e}", export.name))?,
                );
            }
        }
        Ok(result)
    }

    /// Apply class defaults for properties omitted by delta serialization.
    fn decode(class: &str, p: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let field = |key: &str| tags.iter().find(|t| t.name == key);
        let number = |key: &str, default: f32| -> Result<f32, String> {
            let Some(t) = field(key) else {
                return Ok(default);
            };
            let n = f32::from_le_bytes(t.data.try_into().map_err(|e| format!("Float {key}: {e}"))?);
            if !n.is_finite() {
                return Err(format!("Nonfinite {key}"));
            }
            Ok(n)
        };
        let choice = |key: &str, default: &str| {
            field(key).map_or_else(|| Ok(default.to_owned()), |t| variant(p, t))
        };
        Ok(match class {
            "InputModifierNegate" => Self::Negate(
                ["bX", "bY", "bZ"].map(|key| field(key).is_none_or(|t| t.flags & 0x10 != 0)),
            ),
            "InputModifierScalar" => Self::Scalar(if let Some(t) = field("Scalar") {
                FArchive::new(t.data)
                    .doubles()
                    .map_err(|e| format!("Input scalar: {e}"))?
            } else {
                [1.; 3]
            }),
            "InputModifierSwizzleAxis" => Self::SwizzleAxis(
                match choice("Order", "YXZ")
                    .map_err(|e| format!("Axis order: {e}"))?
                    .as_str()
                {
                    "YXZ" => [1, 0, 2],
                    "ZYX" => [2, 1, 0],
                    "XZY" => [0, 2, 1],
                    "YZX" => [1, 2, 0],
                    "ZXY" => [2, 0, 1],
                    s => return Err(format!("Unknown swizzle {s}")),
                },
            ),
            "InputModifierDeadZone" => {
                let lower =
                    number("LowerThreshold", 0.2).map_err(|e| format!("Dead zone minimum: {e}"))?;
                let upper =
                    number("UpperThreshold", 1.).map_err(|e| format!("Dead zone maximum: {e}"))?;
                if lower < 0. || upper <= lower {
                    return Err(format!("Invalid dead zone {lower}..{upper}"));
                }
                let kind = match choice("Type", "Radial")
                    .map_err(|e| format!("Dead zone type: {e}"))?
                    .as_str()
                {
                    "Axial" => DeadZoneType::Axial,
                    "Radial" => DeadZoneType::Radial,
                    "UnscaledRadial" => DeadZoneType::UnscaledRadial,
                    s => return Err(format!("Unknown dead zone {s}")),
                };
                Self::DeadZone { lower, upper, kind }
            }
            _ => return Err(format!("Unsupported input object {class}")),
        })
    }

    /// Transform a key vector while preserving the action's declared dimensions.
    pub fn modify_raw(
        &mut self,
        v: [f64; 3],
        dimensions: usize,
        dt: f32,
    ) -> Result<[f64; 3], String> {
        let mut out = match *self {
            Self::Blueprint(ref mut graph) => graph
                .evaluate(v, dimensions, dt)
                .map_err(|e| format!("ModifyRaw: {e}"))?,
            Self::Negate(mask) => std::array::from_fn(|i| if mask[i] { -v[i] } else { v[i] }),
            Self::SwizzleAxis(order) => order.map(|i| v[i]),
            Self::Scalar(_) if dimensions == 0 => v,
            Self::Scalar(scale) => std::array::from_fn(|i| v[i] * scale[i]),
            Self::DeadZone {
                lower,
                upper,
                ref kind,
            } => {
                let scale =
                    |x: f32| x.signum() * ((x.abs() - lower) / (upper - lower)).clamp(0., 1.);
                if matches!(kind, DeadZoneType::Axial) || dimensions <= 1 {
                    v.map(|x| f64::from(scale(x as f32)))
                } else {
                    let length = v.iter().map(|x| x * x).sum::<f64>().sqrt();
                    if length == 0. || length < f64::from(lower) {
                        [0.; 3]
                    } else {
                        let magnitude = if matches!(kind, DeadZoneType::UnscaledRadial) {
                            (length as f32).min(upper)
                        } else {
                            scale(length as f32)
                        };
                        v.map(|x| x / length * f64::from(magnitude))
                    }
                }
            }
        };
        out[dimensions.clamp(1, 3)..].fill(0.);
        Ok(out)
    }
}
