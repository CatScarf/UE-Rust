use crate::vbap;

const KINDA_SMALL_NUMBER: f32 = 1.0e-4;

#[derive(Clone, Copy, Debug)]
struct FEntry {
    speaker: vbap::FSpeaker,
    dir: [f32; 2],
    beta: f32,
}

/// Speaker-Placement Correction Amplitude Panning for a horizontal ring.
pub struct FSpcap2D {
    entries: Vec<FEntry>,
    tightness: f32,
}

impl FSpcap2D {
    /// Build a panner from speakers, clamping tightness to at least zero.
    pub fn new(in_speakers: &[vbap::FSpeaker], in_tightness: f32) -> Self {
        let mut panner = Self {
            entries: Vec::new(),
            tightness: in_tightness.max(0.0),
        };
        panner.build(in_speakers);
        panner
    }

    /// Keep ground-plane speakers and precompute their effective speaker counts.
    fn build(&mut self, in_speakers: &[vbap::FSpeaker]) {
        self.entries.clear();
        for speaker in in_speakers {
            if speaker.elevation_degrees.abs() > KINDA_SMALL_NUMBER {
                continue;
            }
            let dir3d = vbap::spherical_to_unit_cartesian(speaker.azimuth_degrees, 0.0);
            let mut dir2d = [dir3d[0], dir3d[1]];
            let length = (dir2d[0] * dir2d[0] + dir2d[1] * dir2d[1]).sqrt();
            if length > 0.0 {
                dir2d[0] /= length;
                dir2d[1] /= length;
            }
            self.entries.push(FEntry {
                speaker: *speaker,
                dir: dir2d,
                beta: 1.0,
            });
        }
        for index in 0..self.entries.len() {
            let mut beta = 0.0f32;
            for other in self.entries.iter() {
                beta += cosine_weight(self.entries[index].dir, other.dir);
            }
            self.entries[index].beta = beta;
        }
    }
}

impl vbap::IDiscretePanner for FSpcap2D {
    /// Compute globally supported, unit-power speaker gains.
    fn compute_gains(
        &self,
        in_params: &vbap::FInputParams,
        out_results: &mut vbap::FOutputParams,
    ) -> bool {
        out_results.reset();
        if self.entries.is_empty() {
            return false;
        }
        let azimuth_clamped = in_params.azimuth_degrees.clamp(-180.0, 180.0);
        let source_dir3d = vbap::spherical_to_unit_cartesian(azimuth_clamped, 0.0);
        let mut source = [source_dir3d[0], source_dir3d[1]];
        let length = (source[0] * source[0] + source[1] * source[1]).sqrt();
        if length > 0.0 {
            source[0] /= length;
            source[1] /= length;
        }
        let mut gains = Vec::with_capacity(self.entries.len());
        let mut power_emitted = 0.0f32;
        for entry in self.entries.iter() {
            let weight = cosine_weight(source, entry.dir);
            let pan = if self.tightness == 1.0 {
                weight
            } else {
                weight.powf(self.tightness)
            };
            let gain = pan / entry.beta;
            gains.push(gain);
            power_emitted += gain * gain;
        }
        if power_emitted < KINDA_SMALL_NUMBER {
            let mut nearest_index = 0usize;
            let mut nearest_dot = -2.0f32;
            for (index, entry) in self.entries.iter().enumerate() {
                let dot = source[0] * entry.dir[0] + source[1] * entry.dir[1];
                if dot > nearest_dot {
                    nearest_dot = dot;
                    nearest_index = index;
                }
            }
            let nearest = self.entries[nearest_index];
            out_results.results.push(vbap::FPanResult {
                channel_id: nearest.speaker.channel_id,
                channel_index: nearest.speaker.channel_index,
                gain: 1.0,
            });
            return true;
        }
        let inv_norm = 1.0 / power_emitted.sqrt();
        for (entry, gain) in self.entries.iter().zip(gains.iter()) {
            let amplitude = gain * inv_norm;
            if amplitude > KINDA_SMALL_NUMBER {
                out_results.results.push(vbap::FPanResult {
                    channel_id: entry.speaker.channel_id,
                    channel_index: entry.speaker.channel_index,
                    gain: amplitude,
                });
            }
        }
        out_results.results.sort_by_key(|result| result.channel_id);
        true
    }
}

/// Return the cosine pan weight between two horizontal unit directions.
fn cosine_weight(a: [f32; 2], b: [f32; 2]) -> f32 {
    0.5 * (1.0 + (a[0] * b[0] + a[1] * b[1]))
}
