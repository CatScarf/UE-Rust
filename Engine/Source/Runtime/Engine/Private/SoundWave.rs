use crate::audio::FWaveModInfo;
use core_uobject::{
    editor_bulk::FEditorBulkData, package::FPackage, property::FPropertyTag as Tag,
};
use ue_core::archive::FArchive;

pub struct USoundWave {
    pub sample_rate: u32,
    pub channels: u16,
    pub volume: f32,
    pub pitch: f32,
    pub looping: bool,
    samples: Vec<f32>,
}

impl USoundWave {
    /// Decode an imported RIFF stream into a shared interleaved source.
    pub fn from_wave(bytes: &[u8]) -> Result<Self, String> {
        let info = FWaveModInfo::read(bytes).map_err(|e| format!("Read wave header: {e}"))?;
        let samples = info.decode().map_err(|e| format!("Decode wave: {e}"))?;
        Ok(Self {
            sample_rate: info.sample_rate,
            channels: info.channels,
            volume: 1.,
            pitch: 1.,
            looping: false,
            samples,
        })
    }

    /// Count complete frames without treating stereo samples as distinct time steps.
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels)
    }

    /// Expose source PCM without copying it per voice.
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// Return the unpitched source duration in seconds.
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / f64::from(self.sample_rate)
    }

    /// Resolve a legacy nonstreaming bulk range relative to the package's bulk data start.
    fn legacy(bytes: &[u8], pkg: &FPackage, ar: &mut FArchive<'_>) -> Result<Self, String> {
        let flags = ar
            .i32("bulk flags")
            .map_err(|e| format!("Wave storage: {e}"))?;
        if flags & !0x50401 != 0 || flags & 1 == 0 {
            return Err(format!("Unsupported legacy sound flags {flags:#x}"));
        }
        let count = ar
            .count("PCM bytes")
            .map_err(|e| format!("Raw size: {e}"))?;
        let size = ar
            .count("stored bytes")
            .map_err(|e| format!("Stored size: {e}"))?;
        if size != count {
            return Err(format!("Compressed legacy wave {size}/{count}"));
        }
        let relative = Self::offset(ar).map_err(|e| format!("Sound payload offset: {e}"))?;
        let base = if flags & 0x10000 == 0 {
            pkg.summary.bulk_data_start
        } else {
            0
        };
        let start = base.checked_add(relative).ok_or("Sound offset overflow")?;
        let end = start.checked_add(size).ok_or("Sound size overflow")?;
        let data = bytes
            .get(start..end)
            .ok_or_else(|| format!("Missing wave bulk data {start}..{end}"))?;
        Self::from_wave(data).map_err(|e| format!("Legacy sound: {e}"))
    }

    /// Read a nonnegative serialized audio storage location.
    fn offset(ar: &mut FArchive<'_>) -> Result<usize, String> {
        let data = ar
            .take(8)
            .map_err(|e| format!("Missing 64-bit field: {e}"))?;
        let value = i64::from_le_bytes(data.try_into().map_err(|e| format!("Field size: {e}"))?);
        usize::try_from(value).map_err(|e| format!("Invalid audio size {value}: {e}"))
    }

    /// Match the editor data ID to the trailer before decompressing the selected payload.
    fn trailer(bytes: &[u8], pkg: &FPackage, ar: &mut FArchive<'_>) -> Result<Self, String> {
        let flags = ar
            .i32("editor flags")
            .map_err(|e| format!("Sound flags: {e}"))?;
        if flags & 0x200 == 0 {
            return Err(format!("Unsupported editor sound storage {flags:#x}"));
        }
        ar.guid()
            .map_err(|e| format!("Wave payload identity: {e}"))?;
        let id = ar.take(20).map_err(|e| format!("Sound hash: {e}"))?;
        let size = Self::offset(ar).map_err(|e| format!("Sound size: {e}"))?;
        let buffers = FEditorBulkData::local_payloads(bytes, pkg)
            .map_err(|e| format!("Read wave trailer: {e}"))?;
        let source = buffers
            .iter()
            .find(|b| b.raw_size == size && b.hash[..20] == *id)
            .ok_or("Wave payload absent from local trailer")?;
        let data = source
            .decompress(256 * 1024 * 1024)
            .map_err(|e| format!("Decompress audio: {e}"))?;
        Self::from_wave(&data).map_err(|e| format!("Editor sound: {e}"))
    }

    /// Load a native uncooked SoundWave and apply its authored playback defaults.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let pkg = FPackage::read(bytes).map_err(|e| format!("Sound package: {e}"))?;
        let asset = pkg
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing sound asset")?;
        let class = pkg
            .object(asset.class)
            .map_err(|e| format!("Sound class: {e}"))?;
        if class != "SoundWave" || pkg.summary.flags & 0x2000 != 0 {
            return Err(format!("Expected a tagged SoundWave, got {class}"));
        }
        let end = asset
            .offset
            .checked_add(asset.size)
            .ok_or("Sound export overflow")?;
        let data = bytes
            .get(asset.offset as usize..end as usize)
            .ok_or("Truncated SoundWave")?;
        let mut ar = FArchive::new(data);
        let fields = if pkg.summary.ue5 < 1010 {
            Tag::fields(&mut ar, &pkg.names, pkg.summary.ue5)
                .map_err(|e| format!("Legacy sound properties: {e}"))?
        } else {
            ar.seek(asset.script.end as usize)
                .map_err(|e| format!("Sound native offset: {e}"))?;
            Tag::read(bytes, &pkg, asset).map_err(|e| format!("Sound properties: {e}"))?
        };
        if ar.boolean().map_err(|e| format!("Sound GUID flag: {e}"))? {
            ar.guid().map_err(|e| format!("Sound GUID: {e}"))?;
        }
        let flags = ar
            .i32("sound flags")
            .map_err(|e| format!("Read sound flags: {e}"))?;
        if flags & 1 != 0 {
            return Err("Cooked sound requires platform decompression".into());
        }
        let mut result = if pkg.summary.ue5 < 1010 {
            Self::legacy(bytes, &pkg, &mut ar)
        } else {
            Self::trailer(bytes, &pkg, &mut ar)
        }
        .map_err(|e| format!("Import {}: {e}", asset.name))?;
        ar.guid()
            .map_err(|e| format!("Compressed sound GUID: {e}"))?;
        for field in fields {
            match field.name.as_str() {
                "Volume" | "Pitch" => {
                    let v = f32::from_le_bytes(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Sound property {}: {e}", field.name))?,
                    );
                    if !v.is_finite() || v < 0. {
                        return Err(format!("Invalid {} {v}", field.name));
                    }
                    if field.name == "Volume" {
                        result.volume = v
                    } else {
                        result.pitch = v
                    }
                }
                "bLooping" => result.looping = field.flags & 16 != 0,
                _ => {}
            }
        }
        Ok(result)
    }
}
