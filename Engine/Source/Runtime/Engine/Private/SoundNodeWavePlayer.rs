use super::{FArchive, FSoundGraph, FSoundParseParameters, FWaveInstance, Tag, USoundWave};
use std::sync::Arc;

impl FSoundGraph<'_> {
    /// Resolve legacy inline object paths and current indexed soft references.
    fn wave_package(&self, fields: &[Tag<'_>]) -> Result<String, String> {
        if let Some(field) = fields.iter().find(|t| t.name == "SoundWaveAssetPtr") {
            let mut ar = FArchive::new(field.data);
            if self.pkg.summary.ue5 >= 1008 {
                let index = ar
                    .i32("wave path")
                    .map_err(|e| format!("Read wave reference: {e}"))?;
                let path = self
                    .pkg
                    .soft_object_path(self.bytes, index)
                    .map_err(|e| format!("Wave soft path: {e}"))?
                    .ok_or("Empty sound wave path")?;
                if !path.sub_path.is_empty() {
                    return Err("Unexpected wave subobject".into());
                }
                return Ok(path.package_name);
            }
            let object = self
                .pkg
                .names
                .resolve(&mut ar)
                .map_err(|e| format!("Wave name: {e}"))?;
            let sub = ar.string().map_err(|e| format!("Wave subobject: {e}"))?;
            if !sub.is_empty() {
                return Err(format!("Unsupported wave subobject {sub}"));
            }
            let (package, _) = object
                .rsplit_once('.')
                .ok_or_else(|| format!("Invalid sound reference {object}"))?;
            return Ok(package.into());
        }
        let id = fields
            .iter()
            .find(|t| t.name == "SoundWave")
            .ok_or("Missing wave player source")?
            .object_index()
            .map_err(|e| format!("Wave import: {e}"))?;
        self.pkg
            .imported_package(id)
            .map_err(|e| format!("Wave package: {e}"))?
            .map(str::to_owned)
            .ok_or("Missing wave import".into())
    }

    /// Share decoded samples across nodes and let the player override direct wave looping.
    pub(super) fn wave_player(
        &mut self,
        fields: &[Tag<'_>],
        params: FSoundParseParameters,
    ) -> Result<f64, String> {
        let name = self
            .wave_package(fields)
            .map_err(|e| format!("Resolve wave: {e}"))?;
        let wave = if let Some(cached) = self.cache.get(&name) {
            cached.clone()
        } else {
            let file = (self.resolve)(&name)
                .map_err(|e| format!("Mount {name}: {e}"))?
                .ok_or_else(|| format!("Missing wave {name}"))?;
            let bytes =
                std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
            let decoded =
                Arc::new(USoundWave::read(&bytes).map_err(|e| format!("Decode {name}: {e}"))?);
            self.cache.insert(name.clone(), decoded.clone());
            decoded
        };
        let looping = fields
            .iter()
            .any(|t| t.name == "bLooping" && t.flags & 16 != 0);
        let rate = f64::from(wave.pitch) * f64::from(params.pitch);
        if rate <= 0.
            || !rate.is_finite()
            || !params.volume.is_finite()
            || params.volume < 0.
            || !params.start.is_finite()
        {
            return Err(format!("Invalid wave parameters for {name}"));
        }
        let end = if looping {
            f64::INFINITY
        } else {
            params.start + wave.duration() / rate
        };
        self.instances.push(FWaveInstance {
            wave,
            volume: params.volume,
            pitch: params.pitch,
            start: params.start,
            looping,
        });
        Ok(end)
    }
}
