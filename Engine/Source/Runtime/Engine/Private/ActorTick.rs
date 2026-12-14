use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone)]
pub(super) struct FActorTickFunction {
    pub enabled: bool,
    initial: bool,
}

impl FActorTickFunction {
    /// Resolve sparse primary tick overrides from all generated defaults in inheritance order.
    pub(super) fn load(layers: &[FGeneratedClassData]) -> Result<Self, String> {
        let mut tick = Self {
            enabled: true,
            initial: true,
        };
        for layer in layers {
            let package = &layer.package;
            let version = package.summary.property_version();
            if version < 1002 && version != 425 {
                continue;
            }
            let cdo = package
                .class_default_object(layer.owner)
                .map_err(|e| format!("Actor tick defaults: {e}"))?;
            let fields = FPropertyTag::read(&layer.bytes, package, cdo)
                .map_err(|e| format!("Actor tick properties: {e}"))?;
            for field in fields.iter().filter(|f| f.name == "PrimaryActorTick") {
                tick.apply(package, field)
                    .map_err(|e| format!("{} tick: {e}", layer.package_name))?;
            }
        }
        Ok(tick)
    }

    /// Apply only explicitly serialized start flags, preserving inherited activation otherwise.
    pub(super) fn apply(
        &mut self,
        package: &FPackage,
        field: &FPropertyTag<'_>,
    ) -> Result<(), String> {
        let mut ar = FArchive::new(field.data);
        let fields =
            FPropertyTag::fields(&mut ar, &package.names, package.summary.property_version())
                .map_err(|e| format!("Decode PrimaryActorTick: {e}"))?;
        for tag in fields {
            if tag.name == "bStartWithTickEnabled" {
                self.initial = tag.flags & 16 != 0;
                self.reset()
            }
        }
        Ok(())
    }

    /// Restore registration state at the end of a play session.
    pub(super) fn reset(&mut self) {
        self.enabled = self.initial
    }
}
