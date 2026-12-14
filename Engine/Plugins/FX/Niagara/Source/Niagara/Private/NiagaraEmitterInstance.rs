use crate::{FSystemAsset, Tag, burst::FNiagaraSpriteBurst};
use ue_core::archive::FArchive;

pub(crate) struct FLocationReceiver {
    pub source: [u32; 4],
    pub lifetime: f32,
    pub width: f32,
    pub material: String,
}

#[derive(Default)]
pub(crate) struct FEmitterBindings {
    pub bursts: Vec<([u32; 4], FNiagaraSpriteBurst)>,
    pub receivers: Vec<FLocationReceiver>,
}

impl FEmitterBindings {
    /// Validate source identifiers after every handle is bound, including forward links.
    pub fn validate(&self) -> Result<(), String> {
        for receiver in &self.receivers {
            if !self.bursts.iter().any(|(id, _)| id == &receiver.source) {
                return Err(format!(
                    "Unknown Niagara event source {:x?}",
                    receiver.source
                ));
            }
        }
        Ok(())
    }

    /// Include the remaining trail lifetime after the last particle event.
    pub fn alive(&self, time: f32) -> bool {
        self.bursts.iter().any(|(id, b)| {
            let tail = self
                .receivers
                .iter()
                .filter(|r| r.source == *id)
                .map(|r| r.lifetime)
                .fold(0., f32::max);
            time < b.time + b.lifetime[1] + tail
        })
    }
}

impl<'a> FSystemAsset<'a> {
    /// Dispatch a single native renderer while preserving the mesh path for mesh collections.
    pub(crate) fn bind_particle_renderer(
        &self,
        h: &[Tag<'a>],
        v: &[Tag<'a>],
        label: &str,
        out: &mut FEmitterBindings,
    ) -> Result<bool, String> {
        let indices =
            crate::field(v, "RendererProperties").map_err(|e| format!("Renderer list: {e}"))?;
        let mut ar = FArchive::new(indices.data);
        if ar
            .count("renderers")
            .map_err(|e| format!("Renderer count: {e}"))?
            != 1
        {
            return Ok(false);
        }
        let id = ar
            .i32("renderer")
            .map_err(|e| format!("Renderer object: {e}"))?;
        let row = usize::try_from(id)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| self.package.exports.get(i))
            .ok_or("Missing renderer export")?;
        let class = self
            .package
            .object(row.class)
            .map_err(|e| format!("Renderer type: {e}"))?;
        if !matches!(
            class,
            "NiagaraSpriteRendererProperties" | "NiagaraRibbonRendererProperties"
        ) {
            return Ok(false);
        }
        let renderer = self
            .export(id, class)
            .map_err(|e| format!("Renderer {id}: {e}"))?;
        let mat = crate::reference(&renderer, "Material")
            .map_err(|e| format!("Particle material: {e}"))?;
        let material = self
            .package
            .imported_package(mat)
            .map_err(|e| format!("Material package: {e}"))?
            .ok_or("Missing particle material")?
            .to_owned();
        if class == "NiagaraSpriteRendererProperties" {
            let key = crate::guid(h, "Id").map_err(|e| format!("Emitter identity: {e}"))?;
            let burst = FNiagaraSpriteBurst::read(self, v, label, material)
                .map_err(|e| format!("Sprite burst: {e}"))?;
            out.bursts.push((key, burst))
        } else {
            let receiver = self
                .receiver(v, label, material)
                .map_err(|e| format!("Ribbon receiver: {e}"))?;
            out.receivers.push(receiver)
        }
        Ok(true)
    }

    /// Resolve the source of a spawned-particle location event and its trail properties.
    fn receiver(
        &self,
        v: &[Tag<'a>],
        label: &str,
        material: String,
    ) -> Result<FLocationReceiver, String> {
        let handlers = crate::rows(
            &self.package,
            v,
            "EventHandlerScriptProps",
            "NiagaraEventScriptProperties",
        )
        .map_err(|e| format!("Event scripts: {e}"))?;
        let [handler] = handlers.as_slice() else {
            return Err(format!("Expected one event source on {label}"));
        };
        let event = crate::name(&self.package, handler, "SourceEventName")
            .map_err(|e| format!("Event name: {e}"))?;
        let mode = crate::name(&self.package, handler, "ExecutionMode")
            .map_err(|e| format!("Event mode: {e}"))?;
        let read = |key: &str| -> Result<i32, String> {
            let tag = crate::field(handler, key).map_err(|e| format!("Event property: {e}"))?;
            FArchive::new(tag.data)
                .i32(key)
                .map_err(|e| format!("Event {key}: {e}"))
        };
        if event != "LocationEvent"
            || !mode.ends_with("SpawnedParticles")
            || read("SpawnNumber").map_err(|e| format!("Event spawns: {e}"))? != 1
            || read("MaxEventsPerFrame").map_err(|e| format!("Event limit: {e}"))? != 0
        {
            return Err(format!("Unsupported Niagara event {event} ({mode})"));
        }
        let source =
            crate::guid(handler, "SourceEmitterID").map_err(|e| format!("Source ID: {e}"))?;
        let spawn = self
            .parameters(v, "SpawnScriptProps")
            .map_err(|e| format!("Ribbon spawn: {e}"))?;
        let init = |field: &str| format!("Constants.{label}.InitializeParticle.{field}");
        let lifetime = spawn
            .scalar(&init("Lifetime"))
            .map_err(|e| format!("Trail lifetime: {e}"))?;
        let width = spawn
            .scalar(&init("Ribbon Width"))
            .map_err(|e| format!("Trail width: {e}"))?;
        if lifetime <= 0. || width <= 0. {
            return Err(format!("Invalid trail on {label}"));
        }
        Ok(FLocationReceiver {
            source,
            lifetime,
            width,
            material,
        })
    }
}
