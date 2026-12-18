use crate::rich_curve::FRichCurve;
use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Debug, Default)]
pub struct UCurveFloat {
    pub float_curve: FRichCurve,
}

impl UCurveFloat {
    /// Read the inline key array of a configured runtime float curve.
    pub fn from_config(raw: &str) -> Result<Option<Self>, String> {
        use ue_core::config::FConfigStruct;
        let curve = FConfigStruct::parse(raw).map_err(|e| format!("Float curve: {e}"))?;
        if curve.member("ExternalCurve").is_some_and(|v| v != "None") {
            return Err("External curve needs an asset resolver".into());
        }
        let Some(data) = curve.member("EditorCurveData") else {
            return Ok(None);
        };
        let record = FConfigStruct::parse(data).map_err(|e| format!("Curve data: {e}"))?;
        FRichCurve::configured(&record)
            .map(|curve| curve.map(|float_curve| Self { float_curve }))
            .map_err(|e| format!("Decode configured float curve: {e}"))
    }

    /// Resolve an embedded CurveFloat by its export name.
    pub fn load(class: &FGeneratedClassData, name: &str) -> Result<Self, String> {
        Self::from_package(&class.package, &class.bytes, name)
            .map_err(|e| format!("Load {name} in {}: {e}", class.package_name))
    }

    /// Resolve a named curve in a standalone package or in an actor export table.
    pub fn from_package(package: &FPackage, bytes: &[u8], name: &str) -> Result<Self, String> {
        let export = package
            .exports
            .iter()
            .find(|e| e.name == name && package.object(e.class) == Ok("CurveFloat"))
            .ok_or_else(|| format!("Missing CurveFloat export {name}"))?;
        let tags = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("Read CurveFloat {name}: {e}"))?;
        let Some(tag) = tags.iter().find(|t| t.name == "FloatCurve") else {
            return Ok(Self::default());
        };
        let float_curve = FRichCurve::read(package, name, tag)
            .map_err(|e| format!("Decode float curve {name}: {e}"))?;
        Ok(Self { float_curve })
    }

    /// Preserve serialized channel indices, including omitted channels on sparse vector curves.
    pub fn channels<const N: usize>(
        class: &FGeneratedClassData,
        name: &str,
        kind: &str,
    ) -> Result<[Option<Self>; N], String> {
        let pkg = &class.package;
        let row = pkg
            .exports
            .iter()
            .find(|e| e.name == name && pkg.object(e.class) == Ok(kind))
            .ok_or_else(|| format!("Missing {kind} {name}"))?;
        let tags = FPropertyTag::read(&class.bytes, pkg, row)
            .map_err(|e| format!("Curve channels {name}: {e}"))?;
        let mut channels = std::array::from_fn(|_| None);
        for tag in tags.iter().filter(|t| t.name == "FloatCurves") {
            let slot = channels
                .get_mut(tag.index)
                .ok_or_else(|| format!("Invalid {kind} channel {}", tag.index))?;
            if slot.is_some() {
                return Err(format!("Duplicate {kind} channel {}", tag.index));
            }
            *slot = Some(
                FRichCurve::read(pkg, name, tag)
                    .map(|float_curve| Self { float_curve })
                    .map_err(|e| format!("{kind} channel {}: {e}", tag.index))?,
            );
        }
        Ok(channels)
    }

    /// Decode an inline FRuntimeFloatCurve tag into a float curve.
    pub fn from_runtime_tag(
        package: &FPackage,
        name: &str,
        tag: &FPropertyTag<'_>,
    ) -> Result<Option<Self>, String> {
        let fields = FPropertyTag::fields(
            &mut FArchive::new(tag.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Runtime float curve {name}: {e}"))?;
        let Some(editor) = fields.iter().find(|t| t.name == "EditorCurveData") else {
            return Ok(None);
        };
        let float_curve = FRichCurve::read(package, name, editor)
            .map_err(|e| format!("Decode runtime curve {name}: {e}"))?;
        Ok(Some(Self { float_curve }))
    }

    /// Report the last key time for timeline playback.
    pub fn end(&self) -> f32 {
        self.float_curve.end()
    }

    /// Sample the scalar channel with the default zero fallback.
    pub fn eval(&self, time: f32) -> f32 {
        self.float_curve.eval(time, 0.)
    }
}
