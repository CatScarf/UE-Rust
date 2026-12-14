use super::{FArchive, FSoundGraph, FSoundParseParameters, Tag};

impl FSoundGraph<'_> {
    /// Read a finite multiplier or time with the native class default.
    pub(super) fn scalar(fields: &[Tag<'_>], key: &str, default: f32) -> Result<f32, String> {
        let Some(field) = fields.iter().find(|t| t.name == key) else {
            return Ok(default);
        };
        let value = f32::from_le_bytes(
            field
                .data
                .try_into()
                .map_err(|e| format!("Read {key}: {e}"))?,
        );
        if !value.is_finite() {
            return Err(format!("Invalid {key}"));
        }
        Ok(value)
    }

    /// Decode the count-prefixed object index or per-input gain arrays.
    fn words(fields: &[Tag<'_>], key: &str) -> Result<Vec<i32>, String> {
        let tag = fields
            .iter()
            .find(|t| t.name == key)
            .ok_or_else(|| format!("Missing {key}"))?;
        let mut ar = FArchive::new(tag.data);
        let count = ar.count(key).map_err(|e| format!("Array {key}: {e}"))?;
        if count > 1024 || tag.data.len() != 4 + count * 4 {
            return Err(format!("Invalid {key} count {count}"));
        }
        (0..count)
            .map(|i| ar.i32(key).map_err(|e| format!("{key}[{i}]: {e}")))
            .collect()
    }

    /// Draw one range sample from a reproducible Unreal random stream.
    fn range(&mut self, fields: &[Tag<'_>], key: &str, default: [f32; 2]) -> Result<f32, String> {
        let min = Self::scalar(fields, &format!("{key}Min"), default[0])
            .map_err(|e| format!("Minimum: {e}"))?;
        let max = Self::scalar(fields, &format!("{key}Max"), default[1])
            .map_err(|e| format!("Maximum: {e}"))?;
        self.seed = self.seed.wrapping_mul(196314165).wrapping_add(907633515);
        let t = f32::from_bits(0x3f800000 | (self.seed >> 9)) - 1.;
        Ok(max + (min - max) * t)
    }

    /// Schedule concurrent branches or advance the next child by the preceding source duration.
    pub(super) fn visit(
        &mut self,
        index: i32,
        mut params: FSoundParseParameters,
        depth: usize,
    ) -> Result<f64, String> {
        if index <= 0 || depth >= 48 || self.remaining == 0 {
            return Err(format!("Invalid or recursive sound node {index}"));
        }
        self.remaining -= 1;
        let node = self
            .pkg
            .exports
            .get(index as usize - 1)
            .ok_or("Missing sound node export")?;
        let class = self
            .pkg
            .object(node.class)
            .map_err(|e| format!("Node class: {e}"))?
            .to_owned();
        let fields = Tag::read(self.bytes, &self.pkg, node)
            .map_err(|e| format!("Read {class} {index}: {e}"))?;
        if class == "SoundNodeWavePlayer" {
            return self
                .wave_player(&fields, params)
                .map_err(|e| format!("Wave player {index}: {e}"));
        }
        let children =
            Self::words(&fields, "ChildNodes").map_err(|e| format!("{class} inputs: {e}"))?;
        let gains = match class.as_str() {
            "SoundNodeMixer" | "SoundNodeConcatenator" => {
                let levels = Self::words(&fields, "InputVolume")
                    .map_err(|e| format!("Branch gains: {e}"))?;
                if levels.len() != children.len() {
                    return Err("Mismatched input volume count".into());
                }
                Some(levels)
            }
            "SoundNodeDelay" => {
                let delay = self
                    .range(&fields, "Delay", [0.; 2])
                    .map_err(|e| format!("Delay duration: {e}"))?;
                params.start += f64::from(delay.max(0.));
                None
            }
            "SoundNodeModulator" => {
                params.volume *= self
                    .range(&fields, "Volume", [0.95, 1.05])
                    .map_err(|e| format!("Volume modulation: {e}"))?;
                params.pitch *= self
                    .range(&fields, "Pitch", [0.95, 1.05])
                    .map_err(|e| format!("Pitch modulation: {e}"))?;
                None
            }
            _ => return Err(format!("Unsupported sound node {class}")),
        };
        let mut end = params.start;
        for (i, child) in children.into_iter().enumerate() {
            if child == 0 {
                continue;
            }
            let mut branch = params;
            if let Some(levels) = &gains {
                branch.volume *= f32::from_bits(levels[i] as u32)
            }
            if class == "SoundNodeConcatenator" {
                if end.is_infinite() {
                    break;
                }
                branch.start = end;
            }
            end = end.max(
                self.visit(child, branch, depth + 1)
                    .map_err(|e| format!("{class} branch {i}: {e}"))?,
            );
        }
        Ok(end)
    }
}
